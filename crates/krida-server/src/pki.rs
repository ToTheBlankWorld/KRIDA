//! The venue's own certificate authority, and the server certificate it signs.
//!
//! KRIDA does not rely on a public CA, and it does not trust the operating
//! system's certificate store. A venue is one owner, one LAN and one server, so
//! the venue generates its own trust anchor (`krida-server init`) and every
//! agent is given that one certificate as its only root. A certificate signed
//! by anything else fails the handshake, which is the property the transport
//! depends on (D-032).
//!
//! Two files are private and two are public:
//!
//! | File | Contents | Who may read it |
//! | --- | --- | --- |
//! | `venue-ca.key` | CA private key | Administrators and SYSTEM only |
//! | `server.key` | Server private key | Administrators and SYSTEM only at generation; the deployment script grants the service account read |
//! | `venue-ca.pem` | CA certificate | Copied to every agent |
//! | `server.pem` | Server certificate | Anyone on the LAN |
//!
//! The private keys are written with an explicit ACL rather than inherited from
//! the directory, because `C:\ProgramData` is readable by every local user and a
//! readable CA key would let any account mint a certificate this venue trusts.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{Datelike as _, Duration as ChronoDuration, Utc};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose, date_time_ymd,
};
use sha2::{Digest, Sha256};

/// CA certificate file name inside the PKI directory.
pub const CA_CERT_FILE: &str = "venue-ca.pem";
/// CA private key file name. Never leaves the server.
pub const CA_KEY_FILE: &str = "venue-ca.key";
/// Server certificate file name.
pub const SERVER_CERT_FILE: &str = "server.pem";
/// Server private key file name. Never leaves the server.
pub const SERVER_KEY_FILE: &str = "server.key";

/// How long the venue CA stays valid, in years.
///
/// Long enough that a venue will not have to re-provision every PC mid-life;
/// short enough that a leaked CA key is not useful forever, and rotation is
/// documented in `SECURITY.md`.
pub const CA_VALIDITY_YEARS: i32 = 10;

/// How long the server certificate stays valid, in years.
///
/// Shorter than the CA on purpose: replacing a server certificate means
/// restarting one process, so there is no reason to make it long-lived.
pub const SERVER_VALIDITY_YEARS: i32 = 2;

/// Fingerprints and paths of the material `init` wrote.
#[derive(Debug, Clone)]
pub struct VenueMaterial {
    /// Directory the files were written to.
    pub directory: PathBuf,
    /// The CA certificate, which agents pin.
    pub ca_path: PathBuf,
    /// The server certificate.
    pub server_cert_path: PathBuf,
    /// The server private key.
    pub server_key_path: PathBuf,
    /// SHA-256 of the CA certificate's DER encoding, lowercase hex.
    ///
    /// Printed by `init` so an operator can compare it with the value an agent
    /// reports, without trusting the file transfer that delivered the CA.
    pub ca_fingerprint: String,
}

/// Generates a venue CA and a server certificate signed by it.
///
/// `names` is the list of names the server certificate is valid for: DNS names
/// and IP addresses in any order (`localhost`, `krida.lan`, `192.168.1.10`). A
/// name that is neither fails the generation rather than producing a
/// certificate that silently omits it.
///
/// # Errors
///
/// Returns an error when the directory cannot be created, a file cannot be
/// written, or the key material cannot be protected on Windows.
pub fn generate(directory: &Path, names: &[String]) -> Result<VenueMaterial> {
    let server_params = server_params(names)?;

    fs::create_dir_all(directory)
        .with_context(|| format!("cannot create the PKI directory {}", directory.display()))?;

    let ca_key_path = directory.join(CA_KEY_FILE);
    let ca_cert_path = directory.join(CA_CERT_FILE);
    let server_key_path = directory.join(SERVER_KEY_FILE);
    let server_cert_path = directory.join(SERVER_CERT_FILE);

    for path in [
        &ca_key_path,
        &ca_cert_path,
        &server_key_path,
        &server_cert_path,
    ] {
        if path.exists() {
            // Overwriting a CA would silently invalidate every agent already
            // provisioned against the old one. An operator who really means it
            // can delete the directory.
            bail!(
                "{} already exists; move it aside before generating a new venue PKI",
                path.display()
            );
        }
    }

    let now = Utc::now();
    let ca_expiry = now + ChronoDuration::days(days_for_years(CA_VALIDITY_YEARS));
    let ca_key = KeyPair::generate().context("cannot generate the CA key")?;
    let mut ca_params = CertificateParams::default();
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "KRIDA Venue CA");
    ca_params
        .distinguished_name
        .push(DnType::OrganizationName, "KRIDA");
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    ca_params.not_before = date_time_ymd(now.year(), to_month(now.month())?, to_day(now.day())?);
    ca_params.not_after = date_time_ymd(
        ca_expiry.year(),
        to_month(ca_expiry.month())?,
        to_day(ca_expiry.day())?,
    );

    let ca_cert = ca_params
        .self_signed(&ca_key)
        .context("cannot self-sign the venue CA")?;
    let ca_key_pem = ca_key.serialize_pem();
    let issuer = Issuer::new(ca_params, ca_key);

    let server_key = KeyPair::generate().context("cannot generate the server key")?;
    let server_cert = server_params
        .signed_by(&server_key, &issuer)
        .context("cannot sign the server certificate")?;

    // The CLI calls this the CA fingerprint and an operator compares it with
    // the certificate delivered to agents, so it must hash the CA itself, not
    // the server leaf signed by it.
    let fingerprint = fingerprint(ca_cert.der());

    write_private(&ca_key_path, ca_key_pem.as_bytes())?;
    write_private(&server_key_path, server_key.serialize_pem().as_bytes())?;
    write_public(&ca_cert_path, ca_cert.pem().as_bytes())?;
    write_public(&server_cert_path, server_cert.pem().as_bytes())?;

    Ok(VenueMaterial {
        directory: directory.to_path_buf(),
        ca_path: ca_cert_path,
        server_cert_path,
        server_key_path,
        ca_fingerprint: fingerprint,
    })
}

/// Issues a new server certificate and key signed by the existing venue CA.
///
/// The CA files are read and left untouched, so agents pinned to the existing
/// `venue-ca.pem` continue to trust the server. Use this to renew the leaf
/// before it expires or to add SAN names (a new LAN name or server address)
/// without re-enrolling the fleet. Restart the server after it succeeds.
///
/// # Errors
///
/// Returns an error when the CA does not exist or cannot be parsed, when the
/// name list is empty or invalid, or when the new files cannot be written.
pub fn rotate_server(directory: &Path, names: &[String]) -> Result<VenueMaterial> {
    let server_params = server_params(names)?;

    let ca_key_path = directory.join(CA_KEY_FILE);
    let ca_cert_path = directory.join(CA_CERT_FILE);
    let server_key_path = directory.join(SERVER_KEY_FILE);
    let server_cert_path = directory.join(SERVER_CERT_FILE);

    for path in [&ca_key_path, &ca_cert_path] {
        if !path.exists() {
            bail!(
                "{} does not exist; run `krida-server init` first",
                path.display()
            );
        }
    }

    let ca_cert_pem = fs::read_to_string(&ca_cert_path)
        .with_context(|| format!("cannot read {}", ca_cert_path.display()))?;
    let ca_key_pem = fs::read_to_string(&ca_key_path)
        .with_context(|| format!("cannot read {}", ca_key_path.display()))?;
    let ca_key = KeyPair::from_pem(&ca_key_pem).context("cannot parse the venue CA key")?;
    let issuer = Issuer::from_ca_cert_pem(&ca_cert_pem, ca_key)
        .context("cannot parse the venue CA certificate")?;
    let ca_der = pem::parse(&ca_cert_pem).context("cannot decode the venue CA certificate PEM")?;
    let ca_fingerprint = fingerprint(ca_der.contents());

    let server_key = KeyPair::generate().context("cannot generate the server key")?;
    let server_cert = server_params
        .signed_by(&server_key, &issuer)
        .context("cannot sign the new server certificate")?;
    let server_key_pem = server_key.serialize_pem();
    let server_cert_pem = server_cert.pem();

    // Replace both leaf files; the CA is never written. A failure between the
    // two writes leaves an old certificate with a new key, which the next
    // rotation fixes — the CA key is untouched and no agent trusts the leaf.
    for path in [&server_key_path, &server_cert_path] {
        if path.exists() {
            fs::remove_file(path).with_context(|| format!("cannot replace {}", path.display()))?;
        }
    }
    write_private(&server_key_path, server_key_pem.as_bytes())?;
    write_public(&server_cert_path, server_cert_pem.as_bytes())?;

    Ok(VenueMaterial {
        directory: directory.to_path_buf(),
        ca_path: ca_cert_path,
        server_cert_path,
        server_key_path,
        ca_fingerprint,
    })
}

/// Builds the server certificate parameters shared by `generate` and
/// `rotate_server`.
fn server_params(names: &[String]) -> Result<CertificateParams> {
    if names.is_empty() {
        bail!("at least one name or IP address is required for the server certificate");
    }
    let mut params = CertificateParams::new(names.to_vec())
        .with_context(|| format!("invalid certificate name in {names:?}"))?;
    params
        .distinguished_name
        .push(DnType::CommonName, names[0].clone());
    params.use_authority_key_identifier_extension = true;
    params.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyEncipherment,
    ];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];

    let now = Utc::now();
    let expiry = now + ChronoDuration::days(days_for_years(SERVER_VALIDITY_YEARS));
    params.not_before = date_time_ymd(now.year(), to_month(now.month())?, to_day(now.day())?);
    params.not_after = date_time_ymd(
        expiry.year(),
        to_month(expiry.month())?,
        to_day(expiry.day())?,
    );
    Ok(params)
}

/// Days covering the requested number of years, including leap days with a
/// small margin.
fn days_for_years(years: i32) -> i64 {
    i64::from(years) * 365 + i64::from(years) / 4 + 1
}

fn to_month(value: u32) -> Result<u8> {
    u8::try_from(value).context("month out of range")
}

fn to_day(value: u32) -> Result<u8> {
    u8::try_from(value).context("day out of range")
}

/// SHA-256 of a DER-encoded certificate, as lowercase hex.
#[must_use]
pub fn fingerprint(der: &[u8]) -> String {
    let digest = Sha256::digest(der);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0x0F), 16).unwrap_or('0'));
    }
    out
}

fn write_public(path: &Path, contents: &[u8]) -> Result<()> {
    let mut file =
        fs::File::create(path).with_context(|| format!("cannot create {}", path.display()))?;
    file.write_all(contents)
        .with_context(|| format!("cannot write {}", path.display()))?;
    file.sync_all()
        .with_context(|| format!("cannot flush {}", path.display()))?;
    Ok(())
}

/// Writes a file that must not be readable by other local accounts.
///
/// The file is created empty and its ACL is tightened *before* the key is
/// written, so the key never exists under the inherited `ProgramData` access
/// that lets every local user read it.
fn write_private(path: &Path, contents: &[u8]) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }

    let mut file = options
        .open(path)
        .with_context(|| format!("cannot create {}", path.display()))?;

    #[cfg(windows)]
    restrict_private_file(path)?;

    file.write_all(contents)
        .with_context(|| format!("cannot write {}", path.display()))?;
    file.sync_all()
        .with_context(|| format!("cannot flush {}", path.display()))?;
    Ok(())
}

/// Replaces a file's ACL with one that names only the provisioning account,
/// administrators and SYSTEM.
///
/// The owner-rights SID is granted rather than a user name: the account that
/// runs `init` is the account that will run the server on a development
/// machine, and a name-based grant would depend on how that account is spelled
/// on a given domain. A deployment that runs the server as a service account
/// must grant that account read access explicitly; that is documented in
/// `SECURITY.md`.
///
/// `icacls` is used for the same reason the agent's installer uses it: the
/// alternative is a direct call into the security APIs for one operation. This
/// runs once, at provisioning time, not on a hot path.
#[cfg(windows)]
fn restrict_private_file(path: &Path) -> Result<()> {
    use std::process::Command;

    const ADMINISTRATORS: &str = "*S-1-5-32-544";
    const LOCAL_SYSTEM: &str = "*S-1-5-18";
    const OWNER_RIGHTS: &str = "*S-1-3-4";

    let icacls = std::env::var_os("SystemRoot").map_or_else(
        || PathBuf::from("icacls.exe"),
        |root| PathBuf::from(root).join("System32").join("icacls.exe"),
    );

    let output = Command::new(&icacls)
        .arg(path)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(format!("{ADMINISTRATORS}:(F)"))
        .arg(format!("{LOCAL_SYSTEM}:(F)"))
        .arg(format!("{OWNER_RIGHTS}:(F)"))
        .output()
        .with_context(|| {
            format!(
                "cannot run {} to protect {}",
                icacls.display(),
                path.display()
            )
        })?;

    if !output.status.success() {
        bail!(
            "{} could not protect {} (exit {}): {}",
            icacls.display(),
            path.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krida-pki-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn generates_a_ca_and_a_signed_server_certificate() {
        let dir = scratch("generate");
        let material =
            generate(&dir, &["localhost".to_owned(), "127.0.0.1".to_owned()]).expect("generate");

        let ca = fs::read_to_string(&material.ca_path).expect("ca pem");
        let server = fs::read_to_string(&material.server_cert_path).expect("server pem");
        assert!(ca.starts_with("-----BEGIN CERTIFICATE-----"));
        assert!(server.starts_with("-----BEGIN CERTIFICATE-----"));
        assert_eq!(material.ca_fingerprint.len(), 64);
        assert!(
            fs::read_to_string(&material.server_key_path)
                .expect("key")
                .contains("PRIVATE KEY")
        );

        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn refuses_to_overwrite_an_existing_authority() {
        let dir = scratch("overwrite");
        generate(&dir, &["localhost".to_owned()]).expect("first");
        let error = generate(&dir, &["localhost".to_owned()]).expect_err("must refuse");
        assert!(error.to_string().contains("already exists"), "{error}");
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn refuses_a_certificate_with_no_names() {
        let dir = scratch("empty");
        let error = generate(&dir, &[]).expect_err("must refuse");
        assert!(error.to_string().contains("at least one name"), "{error}");
    }

    #[test]
    fn a_fingerprint_is_stable_and_hexadecimal() {
        let first = fingerprint(b"krida");
        assert_eq!(first, fingerprint(b"krida"));
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(first, fingerprint(b"krida!"));
    }

    /// Minimal base64 decoder for certificate PEM bodies; the test deliberately
    /// does not depend on a code path it is trying to check.
    fn pem_der(pem: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buffer: u32 = 0;
        let mut bits: u32 = 0;
        for character in pem
            .lines()
            .filter(|line| !line.starts_with("-----"))
            .flat_map(str::chars)
        {
            let value = match character {
                'A'..='Z' => character as u32 - 'A' as u32,
                'a'..='z' => character as u32 - 'a' as u32 + 26,
                '0'..='9' => character as u32 - '0' as u32 + 52,
                '+' => 62,
                '/' => 63,
                '=' => break,
                _ => continue,
            };
            buffer = (buffer << 6) | value;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(((buffer >> bits) & 0xFF) as u8);
            }
        }
        out
    }

    #[test]
    fn the_reported_fingerprint_is_the_ca_not_the_server_certificate() {
        let dir = scratch("fingerprint");
        let material = generate(&dir, &["localhost".to_owned()]).expect("generate");
        let ca = fs::read_to_string(&material.ca_path).expect("ca pem");
        let server = fs::read_to_string(&material.server_cert_path).expect("server pem");
        assert_eq!(material.ca_fingerprint, fingerprint(&pem_der(&ca)));
        assert_ne!(material.ca_fingerprint, fingerprint(&pem_der(&server)));
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn rotates_the_server_leaf_without_touching_the_ca() {
        let dir = scratch("rotate");
        let first =
            generate(&dir, &["localhost".to_owned(), "127.0.0.1".to_owned()]).expect("generate");
        let ca_before = fs::read(&first.ca_path).expect("ca pem");
        let ca_key_before = fs::read(dir.join(CA_KEY_FILE)).expect("ca key");
        let leaf_before = fs::read(&first.server_cert_path).expect("server pem");
        let key_before = fs::read(&first.server_key_path).expect("server key");

        let rotated = rotate_server(
            &dir,
            &[
                "localhost".to_owned(),
                "127.0.0.1".to_owned(),
                "krida.lan".to_owned(),
            ],
        )
        .expect("rotate");

        assert_eq!(rotated.ca_fingerprint, first.ca_fingerprint);
        assert_eq!(
            fs::read(&rotated.ca_path).expect("ca pem"),
            ca_before,
            "the CA certificate must not change"
        );
        assert_eq!(
            fs::read(dir.join(CA_KEY_FILE)).expect("ca key"),
            ca_key_before,
            "the CA key must not change"
        );
        assert_ne!(
            fs::read(&rotated.server_cert_path).expect("server pem"),
            leaf_before
        );
        assert_ne!(
            fs::read(&rotated.server_key_path).expect("server key"),
            key_before
        );
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn rotation_refuses_a_directory_without_a_ca() {
        let dir = scratch("rotate-missing");
        let error = rotate_server(&dir, &["localhost".to_owned()]).expect_err("must refuse");
        assert!(error.to_string().contains("does not exist"), "{error}");
        let _ = fs::remove_dir_all(&dir);
    }
}
