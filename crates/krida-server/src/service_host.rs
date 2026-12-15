//! Windows service registration and lifecycle for the KRIDA server.
//!
//! The console entry point stays the development path. On a venue server the
//! binary is registered with the Service Control Manager as `KRIDAServer`,
//! running as `NT AUTHORITY\LocalService`, and launched with `service run`.
//! In that mode the configuration comes from
//! `%ProgramData%\KRIDA-Server\server.env` (see [`crate::Config::from_file`])
//! rather than from machine-wide environment variables, so the database
//! password lives in one ACL-protected file instead of the registry
//! environment shared by every local process.
//!
//! ## Why this module holds `unsafe`
//!
//! The `windows-service` crate's `define_windows_service!` macro expands to an
//! `extern "system"` entry point with raw pointers. Every other module in the
//! workspace still denies `unsafe`; the opt-in is limited to this file and the
//! macro is the only generated unsafe boundary. The exception is recorded in
//! D-058 and AGENTS.md §6.

#![allow(unsafe_code)]

/// Name the SCM knows the server by.
pub const SERVICE_NAME: &str = "KRIDAServer";

/// Resolves the server data directory (`%ProgramData%\KRIDA-Server`).
#[must_use]
pub fn data_dir() -> std::path::PathBuf {
    std::env::var_os("ProgramData").map_or_else(
        || std::path::PathBuf::from(r"C:\ProgramData\KRIDA-Server"),
        |root| std::path::PathBuf::from(root).join(super::SERVICE_DATA_DIR_NAME),
    )
}

#[cfg(windows)]
mod imp {
    use std::ffi::{OsStr, OsString};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use anyhow::{Context, Result, bail};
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

    use super::{SERVICE_NAME, data_dir};
    use crate::{init_logging, record_service_failure, run_server};
    use krida_server::Config;

    const SERVICE_DISPLAY_NAME: &str = "KRIDA Server";
    const SERVICE_DESCRIPTION: &str =
        "KRIDA gaming-centre server: dashboard, agent API, alert engine and audit trail.";
    const SERVICE_ACCOUNT: &str = "NT AUTHORITY\\LocalService";
    const SERVICE_TYPE: ServiceType = ServiceType::OWN_PROCESS;

    /// File the service reads its runtime configuration from.
    const ENV_FILE_NAME: &str = "server.env";

    fn manager(access: ServiceManagerAccess) -> Result<ServiceManager> {
        ServiceManager::local_computer(None::<&str>, access).map_err(|error| {
            anyhow::anyhow!(
                "cannot open the service manager: {error} \
                 (installation and control require an elevated process)"
            )
        })
    }

    /// Registers the service, replacing a previous registration under the same
    /// name.
    pub fn install() -> Result<()> {
        let executable =
            std::env::current_exe().context("cannot resolve the server executable path")?;
        let manager =
            manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;

        if let Ok(existing) = manager.open_service(SERVICE_NAME, ServiceAccess::DELETE) {
            let _ = existing.delete();
        }

        let info = ServiceInfo {
            name: OsString::from(SERVICE_NAME),
            display_name: OsString::from(SERVICE_DISPLAY_NAME),
            service_type: SERVICE_TYPE,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: executable.clone(),
            launch_arguments: vec![OsString::from("service"), OsString::from("run")],
            dependencies: Vec::<windows_service::service::ServiceDependency>::new(),
            account_name: Some(OsString::from(SERVICE_ACCOUNT)),
            account_password: None,
        };

        let service = manager
            .create_service(
                &info,
                ServiceAccess::CHANGE_CONFIG | ServiceAccess::QUERY_CONFIG | ServiceAccess::START,
            )
            .map_err(|error| {
                anyhow::anyhow!("cannot create the {SERVICE_NAME} service: {error}")
            })?;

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
            .map_err(|error| anyhow::anyhow!("cannot set the failure actions: {error:?}"))?;
        service
            .set_failure_actions_on_non_crash_failures(true)
            .map_err(|error| {
                anyhow::anyhow!("cannot enable failure actions on clean exits: {error:?}")
            })?;
        if let Err(error) = service.set_description(SERVICE_DESCRIPTION) {
            tracing::warn!(%error, "could not set the service description");
        }

        info!(
            service = SERVICE_NAME,
            executable = %executable.display(),
            "service installed"
        );
        Ok(())
    }

    /// Stops the service if it is running and removes the registration.
    pub fn uninstall() -> Result<()> {
        let manager = manager(ServiceManagerAccess::CONNECT)?;
        let service = manager
            .open_service(
                SERVICE_NAME,
                ServiceAccess::STOP | ServiceAccess::DELETE | ServiceAccess::QUERY_STATUS,
            )
            .map_err(|error| {
                anyhow::anyhow!("the {SERVICE_NAME} service is not installed: {error}")
            })?;

        let deadline = Instant::now() + Duration::from_secs(30);
        let mut last_error: Option<String> = None;
        loop {
            let state = service
                .query_status()
                .map_err(|error| {
                    anyhow::anyhow!("cannot query the {SERVICE_NAME} service: {error}")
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
                bail!(
                    "the {SERVICE_NAME} service did not stop within 30 s{}",
                    reason.unwrap_or_default()
                );
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        service.delete().map_err(|error| {
            anyhow::anyhow!("cannot delete the {SERVICE_NAME} service: {error}")
        })?;
        info!(service = SERVICE_NAME, "service uninstalled");
        Ok(())
    }

    /// Asks the SCM to start the service.
    pub fn start() -> Result<()> {
        let manager = manager(ServiceManagerAccess::CONNECT)?;
        let service = manager
            .open_service(
                SERVICE_NAME,
                ServiceAccess::START | ServiceAccess::QUERY_STATUS,
            )
            .map_err(|error| {
                anyhow::anyhow!("the {SERVICE_NAME} service is not installed: {error}")
            })?;
        let no_arguments: [&OsStr; 0] = [];
        service
            .start(&no_arguments)
            .map_err(|error| anyhow::anyhow!("cannot start the {SERVICE_NAME} service: {error}"))?;
        Ok(())
    }

    /// Asks the SCM to stop the service.
    pub fn stop() -> Result<()> {
        let manager = manager(ServiceManagerAccess::CONNECT)?;
        let service = manager
            .open_service(
                SERVICE_NAME,
                ServiceAccess::STOP | ServiceAccess::QUERY_STATUS,
            )
            .map_err(|error| {
                anyhow::anyhow!("the {SERVICE_NAME} service is not installed: {error}")
            })?;
        service
            .stop()
            .map_err(|error| anyhow::anyhow!("cannot stop the {SERVICE_NAME} service: {error}"))?;
        Ok(())
    }

    /// Returns the SCM state as a lowercase word.
    pub fn state() -> Result<String> {
        let manager = manager(ServiceManagerAccess::CONNECT)?;
        let service = manager
            .open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS)
            .map_err(|error| {
                anyhow::anyhow!("the {SERVICE_NAME} service is not installed: {error}")
            })?;
        service
            .query_status()
            .map(|status| format!("{:?}", status.current_state).to_lowercase())
            .map_err(|error| anyhow::anyhow!("cannot query the service status: {error}"))
    }

    windows_service::define_windows_service!(ffi_service_main, service_main);

    /// Runs the dispatcher; blocks until the service stops.
    pub fn run_service() -> Result<()> {
        service_dispatcher::start(SERVICE_NAME, ffi_service_main).map_err(|error| {
            anyhow::anyhow!(
                "cannot start the service dispatcher: {error} \
                 (run the binary with `service run` only from the SCM)"
            )
        })
    }

    fn service_main(_arguments: Vec<OsString>) {
        if let Err(error) = service_body() {
            error!(%error, "service stopped after an error");
            record_service_failure(&format!("{error:#}"));
        }
    }

    fn service_body() -> Result<()> {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        let handler_shutdown = shutdown_tx.clone();

        let status_handle =
            service_control_handler::register(SERVICE_NAME, move |event| match event {
                ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
                ServiceControl::Stop | ServiceControl::Shutdown => {
                    let _ = handler_shutdown.send(true);
                    ServiceControlHandlerResult::NoError
                }
                _ => ServiceControlHandlerResult::NotImplemented,
            })
            .map_err(|error| anyhow::anyhow!("cannot register the control handler: {error}"))?;

        report(
            &status_handle,
            ServiceState::StartPending,
            1,
            Duration::from_secs(30),
        )?;

        let env_path = env_file_path();
        let config = match Config::from_file(&env_path) {
            Ok(config) => config,
            Err(error) => {
                report(&status_handle, ServiceState::Stopped, 0, Duration::ZERO)?;
                return Err(error.context(format!(
                    "cannot load service configuration from {}",
                    env_path.display()
                )));
            }
        };
        let _log_guard = init_logging(&config)?;

        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                report(&status_handle, ServiceState::Stopped, 0, Duration::ZERO)?;
                return Err(anyhow::anyhow!("cannot start the async runtime: {error}"));
            }
        };

        report(&status_handle, ServiceState::Running, 0, Duration::ZERO)?;
        let outcome = runtime.block_on(run_server(config, shutdown_rx));
        report(&status_handle, ServiceState::Stopped, 0, Duration::ZERO)?;

        match outcome {
            Ok(()) => {
                info!(service = SERVICE_NAME, "service stopped");
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    fn report(
        handle: &ServiceStatusHandle,
        state: ServiceState,
        checkpoint: u32,
        wait_hint: Duration,
    ) -> Result<()> {
        let accepted = match state {
            ServiceState::Running => ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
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
            .map_err(|error| anyhow::anyhow!("cannot report service status: {error}"))
    }

    /// The service configuration file inside the server data directory.
    fn env_file_path() -> PathBuf {
        data_dir().join(ENV_FILE_NAME)
    }
}

#[cfg(windows)]
pub use imp::{install, run_service, start, state, stop, uninstall};

#[cfg(not(windows))]
mod stub {
    use anyhow::{Result, bail};

    fn unsupported() -> Result<()> {
        bail!("Windows service commands are available only on Windows")
    }

    pub fn install() -> Result<()> {
        unsupported()
    }
    pub fn uninstall() -> Result<()> {
        unsupported()
    }
    pub fn start() -> Result<()> {
        unsupported()
    }
    pub fn stop() -> Result<()> {
        unsupported()
    }
    pub fn state() -> Result<String> {
        bail!("Windows service commands are available only on Windows")
    }
    pub fn run_service() -> Result<()> {
        unsupported()
    }
}

#[cfg(not(windows))]
pub use stub::{install, run_service, start, state, stop, uninstall};
