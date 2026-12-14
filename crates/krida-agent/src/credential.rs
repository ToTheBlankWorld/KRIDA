//! The agent's credential, and the file it lives in.
//!
//! Once a PC is enrolled, the server identifies it by a 256-bit bearer token.
//! That token is the agent's whole identity, so it is treated like a private
//! key:
//!
//! * It is never written to the configuration file, the log, the outbox or the
//!   health report. The configuration file holds the *enrolment* token, which is
//!   single-use and can be deleted once the PC exists.
//! * It is sealed with DPAPI at machine scope before it touches the disk, so a
//!   copied file is useless on another machine.
//! * It is written atomically, with the ACL tightened before any byte is
//!   written, so there is no window in which it exists with inherited access.
//!
//! The PC identifier is stored beside the secret because the agent needs it to
//! compose events, and it is not a secret: the server still decides which PC a
//! credential belongs to, and refuses an event naming any other.

use std::fs;
use std::io::Write as _;
use std::path::Path;

use krida_core::ids::PcId;
use serde::{Deserialize, Serialize};

use crate::error::AgentError;
use crate::platform::dpapi;

/// On-disk record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Sealed {
    /// Schema version, so a future format change is detected rather than
    /// misparsed.
    version: u8,
    /// The PC this credential belongs to.
    pc_id: PcId,
    /// The bearer token, in the clear inside the sealed blob.
    secret: String,
}

/// File format version. Bumped only when the layout changes incompatibly.
const VERSION: u8 = 1;

/// An enrolled agent's identity.
#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    /// The PC this agent is.
    pub pc_id: PcId,
    /// The bearer token. Never logged.
    secret: String,
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A derived Debug would put the secret into any `{:?}` an operator or a
        // test adds later. The PC id is enough to locate the record.
        formatter
            .debug_struct("Credential")
            .field("pc_id", &self.pc_id)
            .field("secret", &"<redacted>")
            .finish()
    }
}

impl Credential {
    /// Wraps a freshly issued secret.
    #[must_use]
    pub fn new(pc_id: PcId, secret: String) -> Self {
        Self { pc_id, secret }
    }

    /// The bearer token, for the `Authorization` header.
    #[must_use]
    pub fn secret(&self) -> &str {
        &self.secret
    }

    /// Reads the credential file.
    ///
    /// Returns `Ok(None)` when the file does not exist, which is the state of a
    /// PC that has not been enrolled yet — not an error.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Io`] when the file cannot be read,
    /// [`AgentError::Runtime`] when it cannot be unsealed, and
    /// [`AgentError::Config`] when the sealed content is not a credential this
    /// build understands.
    pub fn load(path: &Path) -> Result<Option<Self>, AgentError> {
        let sealed = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(io_error(format!(
                    "cannot read the credential {}: {error}",
                    path.display()
                )));
            }
        };

        let opened = dpapi::unseal(&sealed)?;
        let record: Sealed = serde_json::from_slice(&opened).map_err(|error| {
            AgentError::Config(format!(
                "the credential file {} does not hold a credential: {error}",
                path.display()
            ))
        })?;

        if record.version != VERSION {
            return Err(AgentError::Config(format!(
                "the credential file {} was written by a different version ({})",
                path.display(),
                record.version
            )));
        }

        Ok(Some(Self {
            pc_id: record.pc_id,
            secret: record.secret,
        }))
    }

    /// Seals and writes the credential.
    ///
    /// The write goes to a temporary file in the same directory and is renamed
    /// over the target, so a crash leaves either the old credential or the new
    /// one — never a truncated file that would force a re-enrolment.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Io`] when the directory or file cannot be written,
    /// and [`AgentError::Runtime`] when sealing fails.
    pub fn save(&self, path: &Path) -> Result<(), AgentError> {
        let record = Sealed {
            version: VERSION,
            pc_id: self.pc_id,
            secret: self.secret.clone(),
        };
        let encoded = serde_json::to_vec(&record).map_err(|error| {
            AgentError::Runtime(format!("cannot encode the credential: {error}"))
        })?;
        let sealed = dpapi::seal(&encoded)?;

        let parent = path
            .parent()
            .ok_or_else(|| io_error(format!("{} has no parent directory", path.display())))?;
        fs::create_dir_all(parent).map_err(|error| {
            io_error(format!(
                "cannot create the credential directory {}: {error}",
                parent.display()
            ))
        })?;

        let temporary = parent.join(format!(
            ".{}.{}.tmp",
            path.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("credential"),
            std::process::id()
        ));

        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }

        let mut file = options.open(&temporary).map_err(|error| {
            io_error(format!(
                "cannot create the temporary credential {}: {error}",
                temporary.display()
            ))
        })?;

        // The ACL is tightened while the file is still empty: writing first and
        // restricting afterwards would leave a readable window.
        #[cfg(windows)]
        restrict_to_agent_accounts(&temporary)?;

        file.write_all(&sealed)
            .map_err(|error| io_error(format!("cannot write {}: {error}", temporary.display())))?;
        file.sync_all()
            .map_err(|error| io_error(format!("cannot flush {}: {error}", temporary.display())))?;
        drop(file);

        fs::rename(&temporary, path).map_err(|error| {
            let _ = fs::remove_file(&temporary);
            io_error(format!(
                "cannot replace {} with the new credential: {error}",
                path.display()
            ))
        })?;
        Ok(())
    }

    /// Removes the credential file, if it exists.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Io`] when the file exists and cannot be removed.
    pub fn delete(path: &Path) -> Result<(), AgentError> {
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io_error(format!(
                "cannot remove the credential {}: {error}",
                path.display()
            ))),
        }
    }
}

/// Builds an [`AgentError::Io`] from a formatted message.
///
/// [`AgentError::Io`] wraps [`std::io::Error`], and the interesting part of such
/// a failure is the path and the cause, which only exist in a sentence.
fn io_error(message: String) -> AgentError {
    AgentError::Io(std::io::Error::other(message))
}

/// Replaces a file's ACL with the accounts that run the agent.
///
/// `ProgramData` is readable by every local user. The credential is DPAPI-sealed
/// as well, but machine-scope DPAPI protects against a stale disk, not against
/// another account on the same machine — the file's ACL is what does that.
#[cfg(windows)]
fn restrict_to_agent_accounts(path: &Path) -> Result<(), AgentError> {
    const ADMINISTRATORS: &str = "*S-1-5-32-544";
    const LOCAL_SYSTEM: &str = "*S-1-5-18";
    const LOCAL_SERVICE: &str = "*S-1-5-19";
    const OWNER_RIGHTS: &str = "*S-1-3-4";

    let icacls = std::env::var_os("SystemRoot").map_or_else(
        || std::path::PathBuf::from("icacls.exe"),
        |root| {
            std::path::PathBuf::from(root)
                .join("System32")
                .join("icacls.exe")
        },
    );

    let output = std::process::Command::new(&icacls)
        .arg(path)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(format!("{OWNER_RIGHTS}:(F)"))
        .arg(format!("{LOCAL_SYSTEM}:(F)"))
        .arg(format!("{ADMINISTRATORS}:(F)"))
        .arg(format!("{LOCAL_SERVICE}:(F)"))
        .output()
        .map_err(|error| {
            io_error(format!(
                "cannot run {} to protect {}: {error}",
                icacls.display(),
                path.display()
            ))
        })?;

    if !output.status.success() {
        return Err(io_error(format!(
            "{} could not protect {} (exit {}): {}",
            icacls.display(),
            path.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let directory =
            std::env::temp_dir().join(format!("krida-cred-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).expect("scratch directory");
        directory
    }

    #[cfg(windows)]
    #[test]
    fn a_saved_credential_can_be_read_back() {
        let directory = scratch("roundtrip");
        let path = directory.join("credential.bin");
        let credential = Credential::new(PcId::new(), "0f".repeat(32));

        credential.save(&path).expect("save");
        let loaded = Credential::load(&path).expect("load").expect("present");
        assert_eq!(loaded, credential);
        assert_eq!(loaded.secret(), credential.secret());

        fs::remove_dir_all(&directory).expect("cleanup");
    }

    #[cfg(windows)]
    #[test]
    fn the_file_does_not_contain_the_secret() {
        let directory = scratch("plaintext");
        let path = directory.join("credential.bin");
        let credential = Credential::new(PcId::new(), "a1b2c3d4e5f6".repeat(6));
        credential.save(&path).expect("save");

        let bytes = fs::read(&path).expect("read");
        let secret = credential.secret().as_bytes().to_vec();
        assert!(
            !bytes.windows(secret.len()).any(|window| window == secret),
            "the sealed file must not contain the token"
        );

        fs::remove_dir_all(&directory).expect("cleanup");
    }

    #[test]
    fn a_missing_file_is_not_an_error() {
        let directory = scratch("missing");
        let path = directory.join("absent.bin");
        assert!(Credential::load(&path).expect("load").is_none());
        Credential::delete(&path).expect("delete is idempotent");
        fs::remove_dir_all(&directory).expect("cleanup");
    }

    #[cfg(windows)]
    #[test]
    fn the_debug_form_does_not_print_the_secret() {
        let credential = Credential::new(PcId::new(), "super-secret-value".to_owned());
        let shown = format!("{credential:?}");
        assert!(!shown.contains("super-secret-value"), "{shown}");
        assert!(shown.contains("redacted"), "{shown}");
    }

    #[cfg(windows)]
    #[test]
    fn saving_replaces_an_existing_credential_atomically() {
        let directory = scratch("replace");
        let path = directory.join("credential.bin");
        let first = Credential::new(PcId::new(), "first".repeat(8));
        first.save(&path).expect("first save");
        let second = Credential::new(PcId::new(), "second".repeat(8));
        second.save(&path).expect("second save");

        let loaded = Credential::load(&path).expect("load").expect("present");
        assert_eq!(loaded, second);

        fs::remove_dir_all(&directory).expect("cleanup");
    }
}
