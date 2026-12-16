//! The venue's own certificate authority, and the server certificate it signs.
//!
//! KRIDA does not rely on a public CA, and it does not trust the operating
//! system's certificate store. A venue is one owner, one LAN and one server, so
//! the venue generates its own trust anchor (`krida-server init`) and every
//! agent is given that one certificate as its only root. A certificate signed
//! by anything else fails the handshake, which is the property the transport
//! depends on (D-032).
//!
//! Four files are private/public and a fifth exists only while a CA rollover
//! is in progress:
//!
//! | File | Contents | Who may read it |
//! | --- | --- | --- |
//! | `venue-ca.key` | CA private key | Administrators and SYSTEM only |
//! | `server.key` | Server private key | Administrators and SYSTEM only at generation; the deployment script grants the service account read |
//! | `venue-ca.pem` | CA certificate | Copied to every agent |
//! | `server.pem` | Server certificate chain (leaf first) | Anyone on the LAN |
//! | `venue-ca-cross.pem` | New CA certificate cross-signed by the old CA | Present only during a CA rollover |
//!
//! The private keys are written with an explicit ACL rather than inherited from
//! the directory, because `C:\ProgramData` is readable by every local user and a
//! readable CA key would let any account mint a certificate this venue trusts.
//!
//! `rotate-ca` replaces the venue CA without re-enrolling the fleet: the new
//! root becomes `venue-ca.pem`, its old-root-signed certificate is written to
//! `venue-ca-cross.pem`, and `server.pem` carries the new leaf followed by
//! `venue-ca-cross.pem`. Agents pinned to the old root validate the chain
//! leaf -> cross-signed CA -> old root; agents given the new root validate the
//! leaf directly. `retire-ca` strips the cross-signed certificate from
//! `server.pem` and removes `venue-ca-cross.pem`, ending old-root trust.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{Datelike as _, Duration as ChronoDuration, Utc};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose, PublicKeyData as _, date_time_ymd,
};
use sha2::{Digest, Sha256};
use x509_parser::certificate::X509Certificate;

/// CA certificate file name inside the PKI directory.
pub const CA_CERT_FILE: &str = "venue-ca.pem";
/// CA private key file name. Never leaves the server.
pub const CA_KEY_FILE: &str = "venue-ca.key";
/// New CA certificate cross-signed by the old CA, present only during a
/// rollover. Never copied to agents; their pinned CA is always `venue-ca.pem`.
pub const CA_CROSS_FILE: &str = "venue-ca-cross.pem";
/// Server certificate file name. During a rollover it holds the leaf followed
/// by the cross-signed CA certificate.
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

/// Fingerprints and paths reported by `rotate-ca`.
#[derive(Debug, Clone)]
pub struct CaRotation {
    /// Directory the files were written to.
    pub directory: PathBuf,
    /// The new root CA certificate, which agents must now pin.
    pub ca_path: PathBuf,
    /// The transitional old-root-signed new CA certificate.
    pub cross_path: PathBuf,
    /// The new server certificate chain.
    pub server_cert_path: PathBuf,
    /// The new server private key.
    pub server_key_path: PathBuf,
    /// SHA-256 of the old CA certificate's DER encoding, lowercase hex.
    pub old_ca_fingerprint: String,
    /// SHA-256 of the new CA certificate's DER encoding, lowercase hex.
    pub new_ca_fingerprint: String,
}

/// Paths and fingerprint reported by `retire-ca`.
#[derive(Debug, Clone)]
pub struct CaRetirement {
    /// Directory the files were read from.
    pub directory: PathBuf,
    /// The current root CA certificate.
    pub ca_path: PathBuf,
    /// The transition certificate that was removed.
    pub removed_cross_path: PathBuf,
    /// SHA-256 of the current CA certificate's DER encoding, lowercase hex.
    pub ca_fingerprint: String,
}

struct VenueCa {
    cert_pem: String,
    cert_der: Vec<u8>,
    key: KeyPair,
    fingerprint: String,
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
    let ca_key = KeyPair::generate().context("cannot generate the CA key")?;
    let mut ca_params = ca_params("KRIDA Venue CA")?;
    ca_params.not_before = date_time_ymd(now.year(), to_month(now.month())?, to_day(now.day())?);
    let ca_expiry = now + ChronoDuration::days(days_for_years(CA_VALIDITY_YEARS));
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
/// `venue-ca.pem` continue to trust the server. During a CA rollover the new
/// leaf is still followed by the cross-signed CA certificate, because agents
/// pinned to the old root need that intermediate to build their chain. Use
/// this to renew the leaf before it expires or to add SAN names (a new LAN
/// name or server address) without re-enrolling the fleet. Restart the server
/// after it succeeds.
///
/// # Errors
///
/// Returns an error when the CA does not exist or cannot be parsed, when the
/// CA key does not match its certificate, when a rollover certificate exists
/// but is invalid, when the name list is empty or invalid, or when the new
/// files cannot be written.
pub fn rotate_server(directory: &Path, names: &[String]) -> Result<VenueMaterial> {
    let server_params = server_params(names)?;

    let ca_cert_path = directory.join(CA_CERT_FILE);
    let server_key_path = directory.join(SERVER_KEY_FILE);
    let server_cert_path = directory.join(SERVER_CERT_FILE);
    let cross_cert_path = directory.join(CA_CROSS_FILE);

    let ca = load_venue_ca(directory)?;
    let ca_fingerprint = ca.fingerprint.clone();

    let transition_pem = if cross_cert_path.exists() {
        let cross_pem = fs::read_to_string(&cross_cert_path)
            .with_context(|| format!("cannot read {}", cross_cert_path.display()))?;
        let cross_der = decode_single_certificate(&cross_pem, "the rollover CA certificate")?;
        let ca_cert = parse_certificate(&ca.cert_der, "the venue CA certificate")?;
        validate_transition_certificate(&cross_der, &ca_cert)?;
        Some(encode_certificate_pem(&cross_der))
    } else {
        None
    };

    let issuer = Issuer::from_ca_cert_pem(&ca.cert_pem, ca.key)
        .context("cannot parse the venue CA certificate")?;

    let server_key = KeyPair::generate().context("cannot generate the server key")?;
    let server_cert = server_params
        .signed_by(&server_key, &issuer)
        .context("cannot sign the new server certificate")?;
    let server_key_pem = server_key.serialize_pem();
    let leaf_pem = server_cert.pem();
    let server_cert_pem = match transition_pem {
        Some(cross_pem) => join_pem_chain(&[&leaf_pem, &cross_pem]),
        None => leaf_pem,
    };

    replace_files(&[
        PendingFile::private(&server_key_path, server_key_pem.as_bytes()),
        PendingFile::public(&server_cert_path, server_cert_pem.as_bytes()),
    ])?;

    Ok(VenueMaterial {
        directory: directory.to_path_buf(),
        ca_path: ca_cert_path,
        server_cert_path,
        server_key_path,
        ca_fingerprint,
    })
}

/// Replaces the venue CA with a new root while keeping existing agents
/// enrolled.
///
/// A new CA key and self-signed root are generated. The new CA certificate is
/// also cross-signed by the old CA and written to `venue-ca-cross.pem`; the
/// new server leaf is signed by the new CA and `server.pem` presents the leaf
/// followed by the cross-signed CA, so agents pinned to the old root and
/// agents pinned to the new root both validate the server. The old CA key is
/// overwritten and its certificate is replaced by the new root in
/// `venue-ca.pem`.
///
/// Agents still pinned to the old root keep working until `retire-ca` removes
/// the cross-signed certificate; new or re-provisioned agents must be given
/// the new `venue-ca.pem`. A second `rotate-ca` is refused until the first
/// rollover is retired.
///
/// # Errors
///
/// Returns an error when no CA exists, when the CA key does not match its
/// certificate, when a rollover is already in progress, when the name list is
/// empty or invalid, or when the new files cannot be written.
pub fn rotate_ca(directory: &Path, names: &[String]) -> Result<CaRotation> {
    let server_params = server_params(names)?;

    let ca_key_path = directory.join(CA_KEY_FILE);
    let ca_cert_path = directory.join(CA_CERT_FILE);
    let cross_cert_path = directory.join(CA_CROSS_FILE);
    let server_key_path = directory.join(SERVER_KEY_FILE);
    let server_cert_path = directory.join(SERVER_CERT_FILE);

    if cross_cert_path.exists() {
        bail!(
            "{} already exists; a venue CA rollover is already in progress. Run `krida-server retire-ca` before rotating the CA again",
            cross_cert_path.display()
        );
    }

    let old_ca = load_venue_ca(directory)?;
    let old_ca_fingerprint = old_ca.fingerprint.clone();
    let old_subject = {
        let cert = parse_certificate(&old_ca.cert_der, "the venue CA certificate")?;
        cert.subject().as_raw().to_vec()
    };
    let old_issuer = Issuer::from_ca_cert_pem(&old_ca.cert_pem, old_ca.key)
        .context("cannot parse the venue CA certificate")?;

    let new_ca_key = KeyPair::generate().context("cannot generate the new CA key")?;
    let (new_ca_params, new_ca_cert) = {
        let mut attempts = 0u8;
        loop {
            let suffix = random_hex(8)?;
            let params = ca_params(&format!("KRIDA Venue CA {suffix}"))?;
            let cert = params
                .self_signed(&new_ca_key)
                .context("cannot self-sign the new venue CA")?;
            let subject = {
                let parsed = parse_certificate(cert.der(), "the new venue CA certificate")?;
                parsed.subject().as_raw().to_vec()
            };
            if subject != old_subject {
                break (params, cert);
            }
            attempts += 1;
            if attempts >= 4 {
                bail!("cannot generate a distinct subject for the new venue CA");
            }
        }
    };

    let mut cross_params = new_ca_params.clone();
    // The intermediate's authority key identifier must name the old CA key
    // that signed it, not the new key it carries.
    cross_params.use_authority_key_identifier_extension = true;
    let cross_cert = cross_params
        .signed_by(&new_ca_key, &old_issuer)
        .context("cannot cross-sign the new venue CA")?;
    let cross_pem = cross_cert.pem();

    let new_ca_key_pem = new_ca_key.serialize_pem();
    let new_ca_pem = new_ca_cert.pem();
    let new_ca_fingerprint = fingerprint(new_ca_cert.der());
    let new_issuer = Issuer::new(new_ca_params, new_ca_key);

    let new_server_key = KeyPair::generate().context("cannot generate the server key")?;
    let new_server_cert = server_params
        .signed_by(&new_server_key, &new_issuer)
        .context("cannot sign the new server certificate")?;
    let new_server_key_pem = new_server_key.serialize_pem();
    let leaf_pem = new_server_cert.pem();
    let server_chain_pem = join_pem_chain(&[&leaf_pem, &cross_pem]);

    replace_files(&[
        PendingFile::private(&ca_key_path, new_ca_key_pem.as_bytes()),
        PendingFile::private(&server_key_path, new_server_key_pem.as_bytes()),
        PendingFile::public(&ca_cert_path, new_ca_pem.as_bytes()),
        PendingFile::public(&cross_cert_path, cross_pem.as_bytes()),
        PendingFile::public(&server_cert_path, server_chain_pem.as_bytes()),
    ])?;

    Ok(CaRotation {
        directory: directory.to_path_buf(),
        ca_path: ca_cert_path,
        cross_path: cross_cert_path,
        server_cert_path,
        server_key_path,
        old_ca_fingerprint,
        new_ca_fingerprint,
    })
}

/// Ends a CA rollover started by [`rotate_ca`], removing old-root trust.
///
/// The cross-signed CA certificate is validated against the current root,
/// `server.pem` must be the current leaf followed by that cross-signed
/// certificate (or already leaf-only after a partial retirement), and then
/// `server.pem` is rewritten to the leaf alone before `venue-ca-cross.pem` is
/// removed. Agents pinned to the new root continue to validate the server;
/// agents still pinned to the old root fail the handshake and must be given
/// the new `venue-ca.pem`.
///
/// # Errors
///
/// Returns an error when no rollover is in progress, when the current CA or
/// rollover certificate cannot be validated, when `server.pem` does not match
/// the rollover certificate, or when the files cannot be rewritten or removed.
pub fn retire_ca(directory: &Path) -> Result<CaRetirement> {
    let ca_cert_path = directory.join(CA_CERT_FILE);
    let cross_cert_path = directory.join(CA_CROSS_FILE);
    let server_cert_path = directory.join(SERVER_CERT_FILE);

    for path in [&ca_cert_path, &cross_cert_path] {
        if !path.exists() {
            if path == &cross_cert_path {
                bail!(
                    "{} does not exist; no venue CA rollover is in progress",
                    path.display()
                );
            }
            bail!(
                "{} does not exist; run `krida-server init` first",
                path.display()
            );
        }
    }

    let ca_pem = fs::read_to_string(&ca_cert_path)
        .with_context(|| format!("cannot read {}", ca_cert_path.display()))?;
    let ca_der = decode_single_certificate(&ca_pem, "the venue CA certificate")?;
    let ca_cert = parse_certificate(&ca_der, "the venue CA certificate")?;
    ensure_self_signed_ca(&ca_cert, "the venue CA certificate")?;
    let ca_fingerprint = fingerprint(&ca_der);

    let cross_pem = fs::read_to_string(&cross_cert_path)
        .with_context(|| format!("cannot read {}", cross_cert_path.display()))?;
    let cross_der = decode_single_certificate(&cross_pem, "the rollover CA certificate")?;
    validate_transition_certificate(&cross_der, &ca_cert)?;

    let server_pem = fs::read_to_string(&server_cert_path)
        .with_context(|| format!("cannot read {}", server_cert_path.display()))?;
    let chain = pem::parse_many(server_pem.as_bytes()).map_err(|error| {
        anyhow::anyhow!("cannot decode {}: {error}", server_cert_path.display())
    })?;
    if chain.is_empty() {
        bail!("{} contains no certificates", server_cert_path.display());
    }
    for block in &chain {
        if block.tag() != "CERTIFICATE" {
            bail!(
                "{} contains a {} PEM block where only certificates are allowed",
                server_cert_path.display(),
                block.tag()
            );
        }
        if chain.len() > 2 {
            bail!(
                "{} contains {} certificates; expected the server leaf and the rollover CA certificate only",
                server_cert_path.display(),
                chain.len()
            );
        }
    }

    let leaf_der = chain[0].contents();
    let leaf = parse_certificate(leaf_der, "the server certificate")?;
    if leaf.issuer().as_raw() != ca_cert.subject().as_raw() {
        bail!(
            "{} is not issued by the current venue CA",
            server_cert_path.display()
        );
    }
    leaf.verify_signature(Some(ca_cert.public_key()))
        .map_err(|error| {
            anyhow::anyhow!(
                "{} does not verify under the current venue CA: {error}",
                server_cert_path.display()
            )
        })?;

    let needs_rewrite = if chain.len() == 2 {
        if chain[1].contents() != cross_der.as_slice() {
            bail!(
                "{} does not contain the certificate from {}; refusing to retire the CA with an unknown chain",
                server_cert_path.display(),
                cross_cert_path.display()
            );
        }
        true
    } else {
        // A previous retirement rewrote the chain but could not remove the
        // rollover file; accepting the leaf-only state lets the operator
        // finish that cleanly.
        false
    };

    if needs_rewrite {
        let leaf_pem = encode_certificate_pem(leaf_der);
        replace_files(&[PendingFile::public(&server_cert_path, leaf_pem.as_bytes())])?;
    }

    fs::remove_file(&cross_cert_path).with_context(|| {
        format!(
            "cannot remove {}; the server certificate chain is already leaf-only, so re-run `krida-server retire-ca` after fixing the file",
            cross_cert_path.display()
        )
    })?;

    Ok(CaRetirement {
        directory: directory.to_path_buf(),
        ca_path: ca_cert_path,
        removed_cross_path: cross_cert_path,
        ca_fingerprint,
    })
}

/// Builds CA parameters with the shared constraints and key usages.
fn ca_params(common_name: &str) -> Result<CertificateParams> {
    let now = Utc::now();
    let expiry = now + ChronoDuration::days(days_for_years(CA_VALIDITY_YEARS));
    let mut params = CertificateParams::default();
    params
        .distinguished_name
        .push(DnType::CommonName, common_name);
    params
        .distinguished_name
        .push(DnType::OrganizationName, "KRIDA");
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    params.not_before = date_time_ymd(now.year(), to_month(now.month())?, to_day(now.day())?);
    params.not_after = date_time_ymd(
        expiry.year(),
        to_month(expiry.month())?,
        to_day(expiry.day())?,
    );
    Ok(params)
}

fn random_hex(byte_count: usize) -> Result<String> {
    let mut bytes = vec![0u8; byte_count];
    getrandom::fill(&mut bytes)
        .map_err(|error| anyhow::anyhow!("cannot obtain random bytes: {error}"))?;
    let mut out = String::with_capacity(byte_count * 2);
    for byte in bytes {
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0x0F), 16).unwrap_or('0'));
    }
    Ok(out)
}

fn load_venue_ca(directory: &Path) -> Result<VenueCa> {
    let ca_key_path = directory.join(CA_KEY_FILE);
    let ca_cert_path = directory.join(CA_CERT_FILE);
    for path in [&ca_key_path, &ca_cert_path] {
        if !path.exists() {
            bail!(
                "{} does not exist; run `krida-server init` first",
                path.display()
            );
        }
    }

    let cert_pem_text = fs::read_to_string(&ca_cert_path)
        .with_context(|| format!("cannot read {}", ca_cert_path.display()))?;
    let cert_der = decode_single_certificate(&cert_pem_text, "the venue CA certificate")?;
    let cert = parse_certificate(&cert_der, "the venue CA certificate")?;
    ensure_self_signed_ca(&cert, "the venue CA certificate")?;

    let key_pem = fs::read_to_string(&ca_key_path)
        .with_context(|| format!("cannot read {}", ca_key_path.display()))?;
    let key = KeyPair::from_pem(&key_pem).context("cannot parse the venue CA key")?;
    ensure_key_matches_certificate(&key, &cert, "the venue CA key")?;

    let cert_pem = encode_certificate_pem(&cert_der);
    let fingerprint = fingerprint(&cert_der);
    Ok(VenueCa {
        cert_pem,
        cert_der,
        key,
        fingerprint,
    })
}

fn decode_single_certificate(pem_text: &str, label: &str) -> Result<Vec<u8>> {
    let blocks = pem::parse_many(pem_text.as_bytes())
        .map_err(|error| anyhow::anyhow!("cannot decode {label}: {error}"))?;
    if blocks.len() != 1 {
        bail!(
            "{label} must contain exactly one PEM certificate, found {}",
            blocks.len()
        );
    }
    if blocks[0].tag() != "CERTIFICATE" {
        bail!("{label} is not a certificate PEM block");
    }
    Ok(blocks[0].contents().to_vec())
}

fn encode_certificate_pem(der: &[u8]) -> String {
    pem::encode(&pem::Pem::new("CERTIFICATE", der.to_vec()))
}

fn join_pem_chain(parts: &[&str]) -> String {
    let mut chain = String::new();
    for part in parts {
        if !chain.is_empty() && !chain.ends_with('\n') {
            chain.push('\n');
        }
        chain.push_str(part);
    }
    if !chain.ends_with('\n') {
        chain.push('\n');
    }
    chain
}

fn parse_certificate<'a>(der: &'a [u8], label: &str) -> Result<X509Certificate<'a>> {
    let (remainder, certificate) = x509_parser::parse_x509_certificate(der)
        .map_err(|error| anyhow::anyhow!("cannot parse {label}: {error}"))?;
    if !remainder.is_empty() {
        bail!("{label} has trailing data after the certificate");
    }
    Ok(certificate)
}

fn ensure_ca_certificate(certificate: &X509Certificate<'_>, label: &str) -> Result<()> {
    let constraints = certificate
        .basic_constraints()
        .map_err(|error| anyhow::anyhow!("{label} has invalid basic constraints: {error}"))?;
    match constraints {
        Some(extension) if extension.value.ca => {}
        _ => bail!("{label} is not a CA certificate"),
    }

    let usage = certificate
        .key_usage()
        .map_err(|error| anyhow::anyhow!("{label} has an invalid key usage extension: {error}"))?;
    match usage {
        Some(extension) if extension.value.key_cert_sign() => {}
        _ => bail!("{label} is not permitted to sign certificates"),
    }
    Ok(())
}

fn ensure_self_signed_ca(certificate: &X509Certificate<'_>, label: &str) -> Result<()> {
    ensure_ca_certificate(certificate, label)?;
    if certificate.subject().as_raw() != certificate.issuer().as_raw() {
        bail!("{label} is not self-signed");
    }
    certificate
        .verify_signature(None)
        .map_err(|error| anyhow::anyhow!("{label} is not self-signed: {error}"))?;
    Ok(())
}

fn ensure_key_matches_certificate(
    key: &KeyPair,
    certificate: &X509Certificate<'_>,
    label: &str,
) -> Result<()> {
    if key.subject_public_key_info().as_slice() != certificate.public_key().raw {
        bail!("{label} does not match the certificate public key");
    }
    Ok(())
}

fn validate_transition_certificate(
    cross_der: &[u8],
    ca_certificate: &X509Certificate<'_>,
) -> Result<()> {
    let cross = parse_certificate(cross_der, "the rollover CA certificate")?;
    ensure_ca_certificate(&cross, "the rollover CA certificate")?;
    if cross.subject().as_raw() != ca_certificate.subject().as_raw() {
        bail!("the rollover CA certificate does not match the current venue CA subject");
    }
    if cross.public_key().raw != ca_certificate.public_key().raw {
        bail!("the rollover CA certificate does not match the current venue CA public key");
    }
    if cross.issuer().as_raw() == cross.subject().as_raw() {
        bail!("the rollover CA certificate is not cross-signed");
    }
    Ok(())
}

struct PendingFile<'a> {
    path: PathBuf,
    contents: &'a [u8],
    private: bool,
}

impl<'a> PendingFile<'a> {
    fn private(path: &Path, contents: &'a [u8]) -> Self {
        Self {
            path: path.to_path_buf(),
            contents,
            private: true,
        }
    }

    fn public(path: &Path, contents: &'a [u8]) -> Self {
        Self {
            path: path.to_path_buf(),
            contents,
            private: false,
        }
    }
}

struct StagedFile {
    target: PathBuf,
    temporary: PathBuf,
    backup: Option<PathBuf>,
    installed: bool,
}

/// Replaces a set of files without exposing a partially written key or
/// deleting the previous material before the replacement is ready.
///
/// Every replacement is first written to a uniquely named file in the same
/// directory (private files get their restrictive ACL before any bytes are
/// written). Existing targets are renamed to backups, staged files are renamed
/// into place, and any failure restores the backups so the previous PKI stays
/// usable. Backups are deleted only after every target is installed.
fn replace_files(files: &[PendingFile<'_>]) -> Result<()> {
    let token = random_hex(12)?;
    let mut staged: Vec<StagedFile> = Vec::with_capacity(files.len());

    for (index, file) in files.iter().enumerate() {
        let temporary = match unique_sibling_path(&file.path, "new", &token, index) {
            Ok(path) => path,
            Err(error) => {
                cleanup_staged(&mut staged);
                return Err(error);
            }
        };
        let written = if file.private {
            write_private(&temporary, file.contents)
        } else {
            write_public(&temporary, file.contents)
        };
        if let Err(error) = written {
            cleanup_staged(&mut staged);
            return Err(error);
        }
        staged.push(StagedFile {
            target: file.path.clone(),
            temporary,
            backup: None,
            installed: false,
        });
    }

    for index in 0..staged.len() {
        let target = staged[index].target.clone();
        if target.exists() {
            let backup = match unique_sibling_path(&target, "backup", &token, index) {
                Ok(path) => path,
                Err(error) => {
                    rollback_staged(&mut staged);
                    return Err(error);
                }
            };
            if let Err(error) = fs::rename(&target, &backup) {
                rollback_staged(&mut staged);
                return Err(error).with_context(|| {
                    format!(
                        "cannot move {} aside while replacing the venue PKI",
                        target.display()
                    )
                });
            }
            staged[index].backup = Some(backup);
        }

        if let Err(error) = fs::rename(staged[index].temporary.clone(), &target) {
            rollback_staged(&mut staged);
            return Err(error)
                .with_context(|| format!("cannot install the replacement {}", target.display()));
        }
        staged[index].installed = true;
    }

    for step in &mut staged {
        if let Some(backup) = step.backup.take()
            && let Err(error) = fs::remove_file(&backup)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err(error).with_context(|| {
                format!(
                    "the new PKI is installed but the old backup {} could not be removed; delete it manually",
                    backup.display()
                )
            });
        }
    }
    Ok(())
}

fn unique_sibling_path(path: &Path, label: &str, token: &str, index: usize) -> Result<PathBuf> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow::anyhow!("{} has no usable file name", path.display()))?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    for attempt in 0..8u8 {
        let candidate = parent.join(format!(".{file_name}.{label}.{token}.{index}.{attempt}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    bail!(
        "cannot find a free temporary name beside {}",
        path.display()
    )
}

fn cleanup_staged(staged: &mut [StagedFile]) {
    for step in staged.iter_mut().rev() {
        if step.temporary.exists() {
            let _ = fs::remove_file(&step.temporary);
        }
    }
}

fn rollback_staged(staged: &mut [StagedFile]) {
    for step in staged.iter_mut().rev() {
        if step.installed {
            let _ = fs::remove_file(&step.target);
            step.installed = false;
        }
        if let Some(backup) = step.backup.take() {
            let _ = fs::rename(&backup, &step.target);
        }
        if step.temporary.exists() {
            let _ = fs::remove_file(&step.temporary);
        }
    }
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

    fn loopback_names() -> Vec<String> {
        vec!["localhost".to_owned(), "127.0.0.1".to_owned()]
    }

    struct TestTlsServer {
        address: std::net::SocketAddr,
        handle: axum_server::Handle<std::net::SocketAddr>,
        join: Option<std::thread::JoinHandle<()>>,
    }

    impl TestTlsServer {
        fn start(cert_path: &Path, key_path: &Path) -> Self {
            let listener =
                std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind test listener");
            let address = listener.local_addr().expect("test listener address");
            let cert_path = cert_path.to_path_buf();
            let key_path = key_path.to_path_buf();
            let handle = axum_server::Handle::new();
            let server_handle = handle.clone();
            let (ready_tx, ready_rx) = std::sync::mpsc::channel();

            let join = std::thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("test runtime");
                runtime.block_on(async move {
                    let rustls =
                        axum_server::tls_rustls::RustlsConfig::from_pem_file(&cert_path, &key_path)
                            .await
                            .expect("load test TLS material");
                    let app = axum::Router::new()
                        .route("/healthz", axum::routing::get(|| async { "ok" }));
                    let serving_handle = server_handle.clone();
                    let listening_handle = server_handle;
                    let serving = tokio::spawn(async move {
                        axum_server::from_tcp_rustls(listener, rustls)
                            .expect("build test TLS server")
                            .handle(serving_handle)
                            .serve(app.into_make_service())
                            .await
                            .expect("serve test TLS");
                    });
                    assert!(
                        listening_handle.listening().await.is_some(),
                        "test TLS server did not start listening"
                    );
                    ready_tx.send(()).expect("signal test server ready");
                    serving.await.expect("test TLS server task");
                });
            });

            ready_rx
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("test TLS server readiness");
            Self {
                address,
                handle,
                join: Some(join),
            }
        }
    }

    impl Drop for TestTlsServer {
        fn drop(&mut self) {
            self.handle
                .graceful_shutdown(Some(std::time::Duration::from_secs(1)));
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }

    fn pinned_client(ca_pem: &[u8]) -> reqwest::blocking::Client {
        let root = reqwest::Certificate::from_pem(ca_pem).expect("parse pinned root");
        reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .no_proxy()
            .tls_certs_only([root])
            .build()
            .expect("build pinned client")
    }

    fn fetch_health(
        client: &reqwest::blocking::Client,
        address: std::net::SocketAddr,
    ) -> Result<String, reqwest::Error> {
        let response = client
            .get(format!("https://{address}/healthz"))
            .send()?
            .error_for_status()?;
        response.text()
    }

    #[test]
    fn rollover_keeps_old_root_trust_while_new_root_also_validates() {
        let dir = scratch("rollover-handshake");
        let names = loopback_names();
        let first = generate(&dir, &names).expect("generate");
        let old_root = fs::read(&first.ca_path).expect("old root");

        let rotation = rotate_ca(&dir, &names).expect("rotate ca");
        assert_eq!(rotation.old_ca_fingerprint, first.ca_fingerprint);
        assert_ne!(rotation.new_ca_fingerprint, rotation.old_ca_fingerprint);
        let new_root = fs::read(&rotation.ca_path).expect("new root");
        assert_eq!(
            rotation.new_ca_fingerprint,
            fingerprint(pem::parse(&new_root).expect("decode new root").contents())
        );

        let cross_pem = fs::read_to_string(&rotation.cross_path).expect("cross pem");
        assert_eq!(
            pem::parse_many(cross_pem.as_bytes())
                .expect("parse cross")
                .len(),
            1
        );
        let chain = pem::parse_many(fs::read(&rotation.server_cert_path).expect("server chain"))
            .expect("parse chain");
        assert_eq!(
            chain.len(),
            2,
            "server.pem must carry leaf and cross-signed CA"
        );

        let server = TestTlsServer::start(&rotation.server_cert_path, &rotation.server_key_path);
        let old_client = pinned_client(&old_root);
        assert_eq!(
            fetch_health(&old_client, server.address).expect("old root trusts the server"),
            "ok"
        );
        let new_client = pinned_client(&new_root);
        assert_eq!(
            fetch_health(&new_client, server.address).expect("new root trusts the server"),
            "ok"
        );

        let other_dir = scratch("rollover-other");
        let other = generate(&other_dir, &names).expect("other generate");
        let other_root = fs::read(&other.ca_path).expect("other root");
        let other_client = pinned_client(&other_root);
        assert!(
            fetch_health(&other_client, server.address).is_err(),
            "an unrelated CA must not validate the server"
        );

        drop(server);
        let _ = fs::remove_dir_all(&other_dir);
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn rotating_the_server_during_a_rollover_preserves_both_roots() {
        let dir = scratch("rollover-rotate-server");
        let names = loopback_names();
        let first = generate(&dir, &names).expect("generate");
        let old_root = fs::read(&first.ca_path).expect("old root");
        let rotation = rotate_ca(&dir, &names).expect("rotate ca");
        let new_root = fs::read(&rotation.ca_path).expect("new root");
        let ca_before = fs::read(&rotation.ca_path).expect("ca before");
        let cross_before = fs::read(&rotation.cross_path).expect("cross before");

        let rotated = rotate_server(
            &dir,
            &[
                "localhost".to_owned(),
                "127.0.0.1".to_owned(),
                "krida.lan".to_owned(),
            ],
        )
        .expect("rotate server");

        assert_eq!(rotated.ca_fingerprint, rotation.new_ca_fingerprint);
        assert_eq!(fs::read(&rotated.ca_path).expect("ca after"), ca_before);
        assert_eq!(
            fs::read(&rotation.cross_path).expect("cross after"),
            cross_before
        );
        let chain = pem::parse_many(fs::read(&rotated.server_cert_path).expect("server chain"))
            .expect("parse chain");
        assert_eq!(
            chain.len(),
            2,
            "rotate-server must keep the cross-signed CA"
        );
        let cross = pem::parse_many(&cross_before).expect("parse cross before");
        assert_eq!(chain[1].contents(), cross[0].contents());

        let server = TestTlsServer::start(&rotated.server_cert_path, &rotated.server_key_path);
        let old_client = pinned_client(&old_root);
        assert_eq!(
            fetch_health(&old_client, server.address).expect("old root trusts the renewed leaf"),
            "ok"
        );
        let new_client = pinned_client(&new_root);
        assert_eq!(
            fetch_health(&new_client, server.address).expect("new root trusts the renewed leaf"),
            "ok"
        );

        drop(server);
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn retiring_the_rollover_removes_old_root_trust_and_keeps_new_root() {
        let dir = scratch("retire-handshake");
        let names = loopback_names();
        let first = generate(&dir, &names).expect("generate");
        let old_root = fs::read(&first.ca_path).expect("old root");
        let rotation = rotate_ca(&dir, &names).expect("rotate ca");
        let new_root = fs::read(&rotation.ca_path).expect("new root");

        let retirement = retire_ca(&dir).expect("retire ca");
        assert_eq!(retirement.ca_fingerprint, rotation.new_ca_fingerprint);
        assert_eq!(retirement.removed_cross_path, rotation.cross_path);
        assert!(
            !rotation.cross_path.exists(),
            "rollover file must be removed"
        );
        let chain = pem::parse_many(fs::read(&rotation.server_cert_path).expect("server chain"))
            .expect("parse chain");
        assert_eq!(
            chain.len(),
            1,
            "server.pem must be leaf-only after retirement"
        );

        let server = TestTlsServer::start(&rotation.server_cert_path, &rotation.server_key_path);
        let new_client = pinned_client(&new_root);
        assert_eq!(
            fetch_health(&new_client, server.address).expect("new root still trusts the server"),
            "ok"
        );
        let old_client = pinned_client(&old_root);
        assert!(
            fetch_health(&old_client, server.address).is_err(),
            "old root must no longer validate the server"
        );

        drop(server);
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn retire_recovers_when_the_server_chain_is_already_leaf_only() {
        let dir = scratch("retire-recovery");
        let names = loopback_names();
        generate(&dir, &names).expect("generate");
        let rotation = rotate_ca(&dir, &names).expect("rotate ca");

        let chain = pem::parse_many(fs::read(&rotation.server_cert_path).expect("server chain"))
            .expect("parse chain");
        let leaf_only = encode_certificate_pem(chain[0].contents());
        fs::write(&rotation.server_cert_path, leaf_only.as_bytes()).expect("write leaf-only chain");

        let retirement = retire_ca(&dir).expect("retire ca");
        assert_eq!(retirement.ca_fingerprint, rotation.new_ca_fingerprint);
        assert!(!rotation.cross_path.exists());
        let after = pem::parse_many(fs::read(&rotation.server_cert_path).expect("server chain"))
            .expect("parse chain");
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].contents(), chain[0].contents());

        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn a_second_ca_rotation_is_refused_until_the_first_is_retired() {
        let dir = scratch("double-rotate");
        let names = loopback_names();
        generate(&dir, &names).expect("generate");
        let rotation = rotate_ca(&dir, &names).expect("first rotate");
        let ca_before = fs::read(&rotation.ca_path).expect("ca before");
        let key_before = fs::read(dir.join(CA_KEY_FILE)).expect("ca key before");
        let server_before = fs::read(&rotation.server_cert_path).expect("server before");

        let error = rotate_ca(&dir, &names).expect_err("second rotate must fail");
        assert!(error.to_string().contains("retire-ca"), "{error}");
        assert_eq!(fs::read(&rotation.ca_path).expect("ca after"), ca_before);
        assert_eq!(
            fs::read(dir.join(CA_KEY_FILE)).expect("key after"),
            key_before
        );
        assert_eq!(
            fs::read(&rotation.server_cert_path).expect("server after"),
            server_before
        );

        retire_ca(&dir).expect("retire first rollover");
        let second = rotate_ca(&dir, &names).expect("rotate after retirement");
        assert_eq!(second.old_ca_fingerprint, rotation.new_ca_fingerprint);
        assert_ne!(second.new_ca_fingerprint, rotation.new_ca_fingerprint);
        assert!(second.cross_path.exists());

        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn rollover_refuses_a_ca_key_that_does_not_match_the_certificate() {
        let dir = scratch("rollover-mismatch");
        let names = loopback_names();
        let first = generate(&dir, &names).expect("generate");
        let ca_before = fs::read(&first.ca_path).expect("ca before");
        let wrong_key = KeyPair::generate().expect("wrong key").serialize_pem();
        fs::write(dir.join(CA_KEY_FILE), wrong_key.as_bytes()).expect("write wrong key");

        let rotate_error = rotate_ca(&dir, &names).expect_err("must refuse mismatch");
        assert!(
            rotate_error.to_string().contains("does not match"),
            "{rotate_error}"
        );
        let server_error = rotate_server(&dir, &names).expect_err("must refuse mismatch");
        assert!(
            server_error.to_string().contains("does not match"),
            "{server_error}"
        );
        assert_eq!(fs::read(&first.ca_path).expect("ca after"), ca_before);
        assert!(!dir.join(CA_CROSS_FILE).exists());

        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn recovery_helpers_refuse_malformed_or_mismatched_rollover_state() {
        let dir = scratch("rollover-malformed");
        let names = loopback_names();
        generate(&dir, &names).expect("generate");
        let rotation = rotate_ca(&dir, &names).expect("rotate ca");
        let server_before = fs::read(&rotation.server_cert_path).expect("server before");
        let key_before = fs::read(&rotation.server_key_path).expect("key before");
        let valid_cross = fs::read(&rotation.cross_path).expect("cross before");

        fs::write(&rotation.cross_path, b"not a pem certificate").expect("write garbage");
        let error = rotate_server(&dir, &names).expect_err("must reject malformed cross");
        assert!(error.to_string().contains("exactly one"), "{error}");
        let error = retire_ca(&dir).expect_err("must reject malformed cross");
        assert!(error.to_string().contains("exactly one"), "{error}");

        let root_pem = fs::read(&rotation.ca_path).expect("root pem");
        fs::write(&rotation.cross_path, root_pem).expect("write self-signed root as cross");
        let error = rotate_server(&dir, &names).expect_err("must reject non-cross-signed cert");
        assert!(error.to_string().contains("not cross-signed"), "{error}");
        let error = retire_ca(&dir).expect_err("must reject non-cross-signed cert");
        assert!(error.to_string().contains("not cross-signed"), "{error}");

        assert_eq!(
            fs::read(&rotation.server_cert_path).expect("server after"),
            server_before
        );
        assert_eq!(
            fs::read(&rotation.server_key_path).expect("key after"),
            key_before
        );
        assert_eq!(
            pem::parse_many(valid_cross.as_slice())
                .expect("original cross parses")
                .len(),
            1
        );

        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn retire_refuses_a_server_chain_with_an_unknown_intermediate() {
        let dir = scratch("retire-unknown-chain");
        let names = loopback_names();
        generate(&dir, &names).expect("generate");
        let rotation = rotate_ca(&dir, &names).expect("rotate ca");

        let chain = pem::parse_many(fs::read(&rotation.server_cert_path).expect("server chain"))
            .expect("parse chain");
        let leaf = encode_certificate_pem(chain[0].contents());
        let root = fs::read_to_string(&rotation.ca_path).expect("root pem");
        let forged = join_pem_chain(&[&leaf, &root]);
        fs::write(&rotation.server_cert_path, forged.as_bytes()).expect("write forged chain");

        let error = retire_ca(&dir).expect_err("must refuse unknown chain");
        assert!(
            error
                .to_string()
                .contains("does not contain the certificate"),
            "{error}"
        );
        assert!(rotation.cross_path.exists());
        assert_eq!(
            fs::read(&rotation.server_cert_path).expect("server after"),
            forged.as_bytes()
        );

        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn ca_commands_refuse_missing_state() {
        let dir = scratch("ca-missing");
        let error = rotate_ca(&dir, &["localhost".to_owned()]).expect_err("must refuse missing CA");
        assert!(error.to_string().contains("does not exist"), "{error}");
        let _ = fs::remove_dir_all(&dir);

        let dir = scratch("retire-none");
        generate(&dir, &loopback_names()).expect("generate");
        let ca_before = fs::read(dir.join(CA_CERT_FILE)).expect("ca before");
        let error = retire_ca(&dir).expect_err("must refuse without rollover");
        assert!(
            error.to_string().contains("no venue CA rollover"),
            "{error}"
        );
        assert_eq!(
            fs::read(dir.join(CA_CERT_FILE)).expect("ca after"),
            ca_before
        );
        assert!(!dir.join(CA_CROSS_FILE).exists());

        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn failed_staging_leaves_existing_files_untouched() {
        let dir = scratch("replace-staging");
        fs::create_dir_all(&dir).expect("create scratch");
        let target = dir.join("existing.pem");
        fs::write(&target, b"old contents").expect("write existing");
        let missing = dir.join("missing").join("other.pem");

        let error = replace_files(&[
            PendingFile::public(&target, b"new contents"),
            PendingFile::public(&missing, b"other contents"),
        ])
        .expect_err("must fail when staging the second file");
        assert!(error.to_string().contains("cannot create"), "{error}");
        assert_eq!(
            fs::read(&target).expect("read existing"),
            b"old contents",
            "an existing target must not be touched when staging fails"
        );
        let leftovers: Vec<String> = fs::read_dir(&dir)
            .expect("read scratch")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name != "existing.pem")
            .collect();
        assert!(
            leftovers.is_empty(),
            "staged temporary files must be cleaned up: {leftovers:?}"
        );

        fs::remove_dir_all(&dir).expect("cleanup");
    }
}
