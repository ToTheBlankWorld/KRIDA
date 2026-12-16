//! Windows service registration and lifecycle.
//!
//! Everything here is the operating-system half of "run as a service": create
//! the registration, report status to the Service Control Manager, and turn
//! control events into the flags [`crate::service::Control`] understands. The
//! monitoring loop itself lives in [`crate::service`] and knows nothing about
//! the SCM, which is why it can be driven from a test.
//!
//! ## Why this module holds the `unsafe`
//!
//! The `windows-service` crate is a safe wrapper, but its
//! [`define_windows_service!`] macro expands to an `extern "system"` entry point
//! with raw pointers, and the workspace denies `unsafe` everywhere else. Keeping
//! the macro here means the agent's own logic stays free of it — the same rule
//! the device layer follows.
//!
//! ## Least privilege
//!
//! The service is installed to run as `NT AUTHORITY\LocalService`, not
//! `LocalSystem`. SetupAPI enumeration and `CM_Register_Notification` need no
//! administrator rights, so the agent is given an account that cannot
//! administer the machine. Installation grants that account modify access to
//! the data directory and nothing else; installation itself is the only step
//! that needs elevation.

#![allow(unsafe_code)]

#[cfg(windows)]
mod imp {
    use std::ffi::{OsStr, OsString};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use tracing::{error, info};
    use windows_service::service::{
        ServiceAccess, ServiceAction, ServiceActionType, ServiceControl, ServiceControlAccept,
        ServiceErrorControl, ServiceExitCode, ServiceFailureActions, ServiceFailureResetPeriod,
        ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
    };
    use windows_service::service_control_handler::{
        self, ServiceControlHandlerResult, ServiceStatusHandle,
    };
    use windows_service::service_dispatcher;
    use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

    use crate::error::AgentError;
    use crate::service::{self, Control, SERVICE_DISPLAY_NAME, SERVICE_NAME, tick_interval};

    /// The service runs in its own process, not shared with a host.
    const SERVICE_TYPE: ServiceType = ServiceType::OWN_PROCESS;

    /// Account the agent runs as. See the module documentation.
    const SERVICE_ACCOUNT: &str = "NT AUTHORITY\\LocalService";

    /// SID of `NT AUTHORITY\LocalService`; used instead of the localised name.
    const LOCAL_SERVICE_SID: &str = "*S-1-5-19";

    /// SID of the built-in Administrators group.
    const ADMINISTRATORS_SID: &str = "*S-1-5-32-544";

    /// Description shown by `sc qc` and the services console.
    const SERVICE_DESCRIPTION: &str =
        "KRIDA gaming-centre monitoring agent: watches peripherals and reports events.";

    fn manager(access: ServiceManagerAccess) -> Result<ServiceManager, AgentError> {
        ServiceManager::local_computer(None::<&str>, access).map_err(|error| {
            AgentError::Service(format!(
                "cannot open the service manager: {error} (installation and control require an elevated process)"
            ))
        })
    }

    /// Whether this process can create a service.
    ///
    /// Used by the CLI to give one clear message instead of a permission error
    /// from an API the operator has never heard of.
    #[must_use]
    pub fn is_elevated() -> bool {
        ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CREATE_SERVICE).is_ok()
    }

    /// Registers the service.
    ///
    /// A previous registration under the same name is removed first, so a
    /// re-install repairs a broken registration instead of failing on it. The
    /// data directory is created and granted to the service account before the
    /// service is created: an install that leaves the account unable to write
    /// would produce a service that starts and immediately fails.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Service`] when the SCM refuses the operation and
    /// [`AgentError::Io`] when the data directory cannot be prepared.
    pub fn install(executable: &Path, data_dir: &Path) -> Result<(), AgentError> {
        std::fs::create_dir_all(data_dir)?;
        std::fs::create_dir_all(data_dir.join("logs"))?;
        grant_service_access(data_dir)?;

        let manager =
            manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;

        // Remove a stale registration. Not being installed is the normal case
        // and is not an error.
        if let Ok(existing) = manager.open_service(SERVICE_NAME, ServiceAccess::DELETE) {
            let _ = existing.delete();
        }

        let info = ServiceInfo {
            name: OsString::from(SERVICE_NAME),
            display_name: OsString::from(SERVICE_DISPLAY_NAME),
            service_type: SERVICE_TYPE,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: executable.to_path_buf(),
            launch_arguments: Vec::<OsString>::new(),
            dependencies: Vec::<windows_service::service::ServiceDependency>::new(),
            account_name: Some(OsString::from(SERVICE_ACCOUNT)),
            account_password: None,
        };

        // The access mask is not the obvious one. `ChangeServiceConfig2` with
        // `SERVICE_CONFIG_FAILURE_ACTIONS` is refused with ERROR_ACCESS_DENIED
        // on a handle that carries only SERVICE_CHANGE_CONFIG, because the
        // action list tells the SCM to restart the service and it checks that
        // the caller could start it. SERVICE_START is what makes the call work,
        // and SERVICE_QUERY_CONFIG is what makes the read-back possible;
        // measured on the reference machine, see D-031.
        let service = manager
            .create_service(
                &info,
                ServiceAccess::CHANGE_CONFIG | ServiceAccess::QUERY_CONFIG | ServiceAccess::START,
            )
            .map_err(|error| {
                AgentError::Service(format!("cannot create the {SERVICE_NAME} service: {error}"))
            })?;

        // A monitoring agent that stops on its own must come back: the whole
        // point of T-04 is that closing the agent cannot hide a theft for long.
        // Three restarts with widening delays, counted per day, covers a
        // transient fault without turning a broken configuration into a tight
        // restart loop.
        service
            .update_failure_actions(ServiceFailureActions {
                reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(24 * 60 * 60)),
                reboot_msg: None,
                command: None,
                actions: Some(vec![
                    ServiceAction {
                        action_type: ServiceActionType::Restart,
                        delay: Duration::from_secs(5),
                    },
                    ServiceAction {
                        action_type: ServiceActionType::Restart,
                        delay: Duration::from_secs(30),
                    },
                    ServiceAction {
                        action_type: ServiceActionType::Restart,
                        delay: Duration::from_secs(60),
                    },
                ]),
            })
            .map_err(|error| {
                AgentError::Service(format!("cannot set the failure actions: {error:?}"))
            })?;
        // Without this flag the SCM only acts on a crash; a start-up failure
        // that reports a non-zero exit code is also a failure worth retrying.
        service
            .set_failure_actions_on_non_crash_failures(true)
            .map_err(|error| {
                AgentError::Service(format!(
                    "cannot enable failure actions on clean exits: {error:?}"
                ))
            })?;

        // A configuration call that returned OK but did not stick would leave a
        // service that looks protected and is not. Reading it back costs one
        // query and turns a silent gap into a failed install.
        let installed_actions = service.get_failure_actions().map_err(|error| {
            AgentError::Service(format!("cannot read back the failure actions: {error:?}"))
        })?;
        check_failure_actions(&installed_actions)?;

        // A missing description is cosmetic; the registration already exists.
        if let Err(error) = service.set_description(SERVICE_DESCRIPTION) {
            tracing::warn!(%error, "could not set the service description");
        }
        info!(
            service = SERVICE_NAME,
            account = SERVICE_ACCOUNT,
            data_dir = %data_dir.display(),
            "service installed"
        );
        Ok(())
    }

    /// Confirms the service is configured to restart itself.
    ///
    /// Only the presence of a restart action is checked: the SCM owns the
    /// delays, and re-deriving them here would test the SCM rather than the
    /// agent's intent.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Service`] when no restart action survived.
    pub(super) fn check_failure_actions(actions: &ServiceFailureActions) -> Result<(), AgentError> {
        let restarts = actions.actions.as_ref().is_some_and(|list| {
            list.iter()
                .any(|action| action.action_type == ServiceActionType::Restart)
        });
        if restarts {
            return Ok(());
        }
        Err(AgentError::Service(
            "the SCM did not keep the restart failure actions; the service would stay down after a \
             crash"
                .to_owned(),
        ))
    }

    /// Stops the service when it is running and removes the registration.
    ///
    /// The registration disappears only after the process has closed its
    /// handles, so a stop is requested and the deletion performed in the same
    /// call. Windows completes the removal when the last handle closes.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Service`] when the service does not exist or the
    /// SCM refuses the deletion.
    pub fn uninstall() -> Result<(), AgentError> {
        let manager = manager(ServiceManagerAccess::CONNECT)?;
        let service = manager
            .open_service(
                SERVICE_NAME,
                ServiceAccess::STOP | ServiceAccess::DELETE | ServiceAccess::QUERY_STATUS,
            )
            .map_err(|error| {
                AgentError::Service(format!(
                    "the {SERVICE_NAME} service is not installed: {error}"
                ))
            })?;

        // Stop the service and wait for the SCM to agree before deleting it.
        //
        // Deleting a running service only marks it for deletion: the agent
        // keeps monitoring and the registration stays visible to `sc query`
        // for as long as the process lives. A stop request that arrives while
        // the service is still starting is refused by the SCM
        // (ERROR_SERVICE_CANNOT_ACCEPT_CTRL), so it is retried rather than
        // ignored — returning success while the agent still runs would leave a
        // live service behind an "uninstalled" report.
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut last_error: Option<String> = None;
        loop {
            let state = service
                .query_status()
                .map_err(|error| {
                    AgentError::Service(format!("cannot query the {SERVICE_NAME} service: {error}"))
                })?
                .current_state;
            if state == ServiceState::Stopped {
                break;
            }
            if state != ServiceState::StopPending
                && let Err(error) = service.stop()
            {
                last_error = Some(error.to_string());
            }
            if Instant::now() >= deadline {
                let reason = last_error.map(|error| format!(": {error}"));
                return Err(AgentError::Service(format!(
                    "the {SERVICE_NAME} service did not stop within 20 s{}",
                    reason.unwrap_or_default()
                )));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        service.delete().map_err(|error| {
            AgentError::Service(format!("cannot delete the {SERVICE_NAME} service: {error}"))
        })?;
        info!(service = SERVICE_NAME, "service uninstalled");
        Ok(())
    }

    /// Asks the SCM to start the service.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Service`] when the service is missing or the SCM
    /// refuses the start.
    pub fn start() -> Result<(), AgentError> {
        let manager = manager(ServiceManagerAccess::CONNECT)?;
        let service = manager
            .open_service(
                SERVICE_NAME,
                ServiceAccess::START | ServiceAccess::QUERY_STATUS,
            )
            .map_err(|error| {
                AgentError::Service(format!(
                    "the {SERVICE_NAME} service is not installed: {error}"
                ))
            })?;
        let no_arguments: [&OsStr; 0] = [];
        service.start(&no_arguments).map_err(|error| {
            AgentError::Service(format!("cannot start the {SERVICE_NAME} service: {error}"))
        })?;
        Ok(())
    }

    /// Asks the SCM to stop the service.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Service`] when the service is missing or the SCM
    /// refuses the stop.
    pub fn stop() -> Result<(), AgentError> {
        let manager = manager(ServiceManagerAccess::CONNECT)?;
        let service = manager
            .open_service(
                SERVICE_NAME,
                ServiceAccess::STOP | ServiceAccess::QUERY_STATUS,
            )
            .map_err(|error| {
                AgentError::Service(format!(
                    "the {SERVICE_NAME} service is not installed: {error}"
                ))
            })?;
        service.stop().map_err(|error| {
            AgentError::Service(format!("cannot stop the {SERVICE_NAME} service: {error}"))
        })?;
        Ok(())
    }

    /// The state the SCM reports.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Service`] when the service is missing.
    pub fn state() -> Result<String, AgentError> {
        let manager = manager(ServiceManagerAccess::CONNECT)?;
        let service = manager
            .open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS)
            .map_err(|error| {
                AgentError::Service(format!(
                    "the {SERVICE_NAME} service is not installed: {error}"
                ))
            })?;
        service
            .query_status()
            .map(|status| format!("{:?}", status.current_state).to_lowercase())
            .map_err(|error| {
                AgentError::Service(format!("cannot query the service status: {error}"))
            })
    }

    /// Hands the process to the service dispatcher.
    ///
    /// This call blocks until the service stops. It must be the first thing a
    /// service-mode process does: Windows expects `StartServiceCtrlDispatcher`
    /// on the main thread within a short window of the process starting.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Service`] when the dispatcher cannot start, which
    /// in practice means the process was not launched by the SCM.
    pub fn run_dispatcher() -> Result<(), AgentError> {
        info!(service = SERVICE_NAME, "starting the service dispatcher");
        service_dispatcher::start(SERVICE_NAME, ffi_service_main).map_err(|error| {
            AgentError::Service(format!(
                "cannot start the service dispatcher: {error} (run the binary without arguments to start the service)"
            ))
        })
    }

    /// Writes a start-up failure where an operator will find it.
    ///
    /// Logging is installed *by* the configuration, so a configuration that
    /// cannot be read leaves no log at all. In that case the only honest
    /// channel is a file in the default data directory, which is readable by
    /// administrators.
    pub fn record_startup_failure(error: &AgentError) {
        let dir = crate::config::default_data_dir();
        let path = dir.join("startup-error.log");
        let message = format!(
            "{} krida-agent failed to start: {error}\n",
            krida_core::timestamp::format(krida_core::timestamp::now())
        );
        let _ = std::fs::create_dir_all(&dir);
        if let Err(write_error) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, message.as_bytes()))
        {
            // Nothing left to report to: no log, no console, no service.
            let _ = write_error;
        }
    }

    /// Grants the service account and administrators access to `data_dir`.
    fn grant_service_access(data_dir: &Path) -> Result<(), AgentError> {
        let icacls = std::env::var_os("SystemRoot").map_or_else(
            || PathBuf::from("icacls.exe"),
            |root| PathBuf::from(root).join("System32").join("icacls.exe"),
        );

        // LocalService gets modify (not full control): it must write the
        // outbox, logs and health file, and must not be able to change the
        // directory's own permissions.
        for (sid, rights) in [
            (LOCAL_SERVICE_SID, "(OI)(CI)M"),
            (ADMINISTRATORS_SID, "(OI)(CI)F"),
        ] {
            let grant = format!("{sid}:{rights}");
            let output = std::process::Command::new(&icacls)
                .arg(data_dir)
                .arg("/grant")
                .arg(&grant)
                .output()
                .map_err(|error| {
                    AgentError::Service(format!(
                        "cannot run {} to grant {sid} access to {}: {error}",
                        icacls.display(),
                        data_dir.display()
                    ))
                })?;
            if !output.status.success() {
                // icacls writes the reason (a bad SID, a read-only volume) to
                // its own streams; keeping the text turns "installation failed"
                // into something an operator can act on.
                let detail = String::from_utf8_lossy(&output.stderr);
                let detail = detail.trim();
                return Err(AgentError::Service(format!(
                    "{} failed to grant {sid} access to {} (exit {}): {detail}",
                    icacls.display(),
                    data_dir.display(),
                    output.status
                )));
            }
        }
        Ok(())
    }

    /// Registers a console control handler that requests a graceful stop.
    ///
    /// Console mode exists so a developer can watch the agent work; a
    /// `Ctrl+C` should stop it the same way the SCM does, not kill it. The
    /// handler itself must be a bare `extern "system"` function, so the control
    /// block is kept in a process-wide slot that the handler reads.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Service`] when Windows refuses the registration.
    pub fn install_stop_on_ctrl_c(control: Arc<Control>) -> Result<(), AgentError> {
        use std::sync::OnceLock;
        use windows::Win32::System::Console::SetConsoleCtrlHandler;
        use windows::core::BOOL;

        static CONTROL: OnceLock<Arc<Control>> = OnceLock::new();
        let _ = CONTROL.set(control);

        unsafe extern "system" fn handler(control_type: u32) -> BOOL {
            // 0 = CTRL_C_EVENT, 1 = CTRL_BREAK_EVENT, 2 = CTRL_CLOSE_EVENT,
            // 5 = CTRL_LOGOFF_EVENT, 6 = CTRL_SHUTDOWN_EVENT. Every one of them
            // is a request to stop; the agent does not distinguish them because
            // the drain path is identical.
            let _ = control_type;
            if let Some(control) = CONTROL.get() {
                control.request_stop();
                // TRUE means the event was handled and the default handler
                // (which would terminate the process) must not run.
                return BOOL::from(true);
            }
            BOOL::from(false)
        }

        // SAFETY: clearing the ignore flag takes no handler and has no
        // preconditions; it only affects this process's console attributes.
        // A console process can be created with CREATE_NEW_PROCESS_GROUP, which
        // disables Ctrl+C for it, so the ignore flag is cleared before the real
        // handler is registered — otherwise Ctrl+C is silently ignored.
        unsafe { SetConsoleCtrlHandler(None, false) }.map_err(|error| {
            AgentError::Service(format!("cannot enable console Ctrl+C: {error}"))
        })?;

        // SAFETY: the handler is a `'static` `extern "system" fn` with the
        // signature `PHANDLER_ROUTINE` requires, it never unwinds, and the
        // control block it reads lives in a `OnceLock` for the process
        // lifetime. Registering the same handler twice is harmless; the second
        // registration is a no-op because the slot is already set.
        unsafe { SetConsoleCtrlHandler(Some(handler), true) }.map_err(|error| {
            AgentError::Service(format!("cannot install the console handler: {error}"))
        })
    }

    /// Registers the control handler, reports status, and runs the agent.
    fn service_body() -> Result<(), AgentError> {
        let control = Arc::new(Control::new());
        let handler_control = Arc::clone(&control);

        // The handler has to report PAUSED/RUNNING back to the SCM, otherwise
        // `sc query` and the services console keep showing "running" while the
        // agent is doing nothing. The status handle only exists after
        // registration, so it is handed to the closure through a slot the body
        // fills in immediately afterwards.
        let status_slot: Arc<Mutex<Option<ServiceStatusHandle>>> = Arc::new(Mutex::new(None));
        let handler_status = Arc::clone(&status_slot);

        let status_handle = service_control_handler::register(SERVICE_NAME, move |event| {
            match event {
                // The SCM asks for the current status; always answer.
                ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
                ServiceControl::Stop | ServiceControl::Shutdown => {
                    handler_control.request_stop();
                    ServiceControlHandlerResult::NoError
                }
                // Pause stops sampling and enumeration but keeps the process
                // and its durable queue in place, which is what pause means for
                // a monitoring agent.
                ServiceControl::Pause => {
                    handler_control.request_pause();
                    report_through(&handler_status, ServiceState::Paused);
                    ServiceControlHandlerResult::NoError
                }
                ServiceControl::Continue => {
                    handler_control.request_resume();
                    report_through(&handler_status, ServiceState::Running);
                    ServiceControlHandlerResult::NoError
                }
                _ => ServiceControlHandlerResult::NotImplemented,
            }
        })
        .map_err(|error| {
            AgentError::Service(format!("cannot register the control handler: {error}"))
        })?;
        if let Ok(mut slot) = status_slot.lock() {
            *slot = Some(status_handle);
        }

        report(
            &status_handle,
            ServiceState::StartPending,
            1,
            Duration::from_secs(15),
        )?;

        let mut runtime = match service::prepare(None, false) {
            Ok(runtime) => runtime,
            Err(error) => {
                record_startup_failure(&error);
                error!(%error, "agent failed to start");
                report(&status_handle, ServiceState::Stopped, 0, Duration::ZERO)?;
                return Err(error);
            }
        };

        report(&status_handle, ServiceState::Running, 0, Duration::ZERO)?;
        let outcome = service::drive(&mut runtime, &control, tick_interval());

        // The loop is out of the way; tell the SCM before returning, even when
        // the run failed, so the console does not show a stale state.
        report(&status_handle, ServiceState::Stopped, 0, Duration::ZERO)?;

        match outcome {
            Ok(summary) => {
                info!(
                    ticks = summary.counters.ticks,
                    enqueued = summary.counters.enqueued,
                    "service stopped"
                );
                Ok(())
            }
            Err(error) => {
                error!(%error, "service stopped after an error");
                Err(error)
            }
        }
    }

    fn report(
        handle: &ServiceStatusHandle,
        state: ServiceState,
        checkpoint: u32,
        wait_hint: Duration,
    ) -> Result<(), AgentError> {
        let accepted = match state {
            // A paused service still has to accept STOP and CONTINUE; an empty
            // set would make `sc continue` fail with "control not accepted".
            ServiceState::Running | ServiceState::Paused => {
                ServiceControlAccept::STOP | ServiceControlAccept::PAUSE_CONTINUE
            }
            _ => ServiceControlAccept::empty(),
        };
        handle
            .set_service_status(ServiceStatus {
                service_type: SERVICE_TYPE,
                current_state: state,
                controls_accepted: accepted,
                exit_code: ServiceExitCode::Win32(0),
                checkpoint,
                wait_hint,
                process_id: None,
            })
            .map_err(|error| AgentError::Service(format!("cannot report service status: {error}")))
    }

    /// Reports a state from inside the control handler.
    ///
    /// A control handler must not block, must not panic and must not hold a lock
    /// the service loop needs; the SCM waits on it. A poisoned lock or a failed
    /// update is therefore swallowed here — the service loop still reports the
    /// terminal state on its way out, so the SCM never keeps a stale one forever.
    fn report_through(slot: &Mutex<Option<ServiceStatusHandle>>, state: ServiceState) {
        if let Ok(slot) = slot.lock()
            && let Some(handle) = *slot
        {
            let _ = report(&handle, state, 0, Duration::ZERO);
        }
    }

    // The macro-generated entry point.
    //
    // The macro emits a private `extern "system"` function; keeping it at
    // module scope means the `unsafe` it expands to is the only thing in the
    // agent that is not plain safe Rust, and it never leaves this module.
    windows_service::define_windows_service!(ffi_service_main, service_main);

    fn service_main(_arguments: Vec<OsString>) {
        if let Err(error) = service_body() {
            // The status has already been reported; the message is for the
            // file an operator will look at.
            record_startup_failure(&error);
        }
    }
}

#[cfg(all(test, windows))]
mod failure_action_tests {
    use std::time::Duration;

    use windows_service::service::{
        ServiceAction, ServiceActionType, ServiceFailureActions, ServiceFailureResetPeriod,
    };

    use super::imp::check_failure_actions;

    fn actions(list: Option<Vec<ServiceAction>>) -> ServiceFailureActions {
        ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(86_400)),
            reboot_msg: None,
            command: None,
            actions: list,
        }
    }

    #[test]
    fn a_restart_action_is_accepted() {
        let configured = actions(Some(vec![ServiceAction {
            action_type: ServiceActionType::Restart,
            delay: Duration::from_secs(5),
        }]));

        assert!(check_failure_actions(&configured).is_ok());
    }

    #[test]
    fn a_service_with_no_actions_is_rejected() {
        // The SCM returns `None` when nothing was configured. Accepting that
        // would report a successful install for a service that never restarts.
        assert!(check_failure_actions(&actions(None)).is_err());
        assert!(check_failure_actions(&actions(Some(Vec::new()))).is_err());
    }

    #[test]
    fn a_list_without_a_restart_is_rejected() {
        let configured = actions(Some(vec![
            ServiceAction {
                action_type: ServiceActionType::RunCommand,
                delay: Duration::from_secs(5),
            },
            ServiceAction {
                action_type: ServiceActionType::None,
                delay: Duration::from_secs(5),
            },
        ]));

        assert!(check_failure_actions(&configured).is_err());
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;

    use crate::error::AgentError;

    /// Whether this process can create a service. Always false off Windows.
    #[must_use]
    pub const fn is_elevated() -> bool {
        false
    }

    /// Unsupported off Windows.
    ///
    /// # Errors
    ///
    /// Always returns [`AgentError::Service`].
    pub fn install(_executable: &Path, _data_dir: &Path) -> Result<(), AgentError> {
        Err(unsupported())
    }

    /// Unsupported off Windows.
    ///
    /// # Errors
    ///
    /// Always returns [`AgentError::Service`].
    pub fn uninstall() -> Result<(), AgentError> {
        Err(unsupported())
    }

    /// Unsupported off Windows.
    ///
    /// # Errors
    ///
    /// Always returns [`AgentError::Service`].
    pub fn start() -> Result<(), AgentError> {
        Err(unsupported())
    }

    /// Unsupported off Windows.
    ///
    /// # Errors
    ///
    /// Always returns [`AgentError::Service`].
    pub fn stop() -> Result<(), AgentError> {
        Err(unsupported())
    }

    /// Unsupported off Windows.
    ///
    /// # Errors
    ///
    /// Always returns [`AgentError::Service`].
    pub fn state() -> Result<String, AgentError> {
        Err(unsupported())
    }

    /// Unsupported off Windows.
    ///
    /// # Errors
    ///
    /// Always returns [`AgentError::Service`].
    pub fn run_dispatcher() -> Result<(), AgentError> {
        Err(unsupported())
    }

    /// Nothing to record: the failure itself is logged by the caller.
    pub fn record_startup_failure(_error: &AgentError) {}

    /// Unsupported off Windows.
    ///
    /// # Errors
    ///
    /// Always returns [`AgentError::Service`].
    pub fn install_stop_on_ctrl_c(
        _control: std::sync::Arc<crate::service::Control>,
    ) -> Result<(), AgentError> {
        Err(unsupported())
    }

    fn unsupported() -> AgentError {
        AgentError::Service("Windows service control is only available on Windows".to_owned())
    }
}

pub use imp::*;
