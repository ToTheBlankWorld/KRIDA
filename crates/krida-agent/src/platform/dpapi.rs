//! Sealing the agent credential at rest with DPAPI.
//!
//! The credential is a bearer token: anything that can read it can write to this
//! PC's record on the server. It is therefore never stored in the configuration
//! file, the log or the outbox. DPAPI with `CRYPTPROTECT_LOCAL_MACHINE` derives
//! the key from the machine's secrets, so a stolen disk or a copied file yields
//! nothing on another machine, and the agent needs no key of its own to keep
//! (D-033).
//!
//! Machine scope rather than user scope is deliberate: the service runs as
//! `LocalService`, and a user-scoped secret would be unreadable after an account
//! change on a gaming PC that an operator has re-imaged.

#[cfg(windows)]
mod imp {
    // DPAPI is a pair of C functions behind pointer arguments; this module is
    // the one place in the agent that is allowed to say so.
    #![allow(unsafe_code)]

    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_LOCAL_MACHINE, CRYPTPROTECT_UI_FORBIDDEN,
        CryptProtectData, CryptUnprotectData,
    };

    use crate::error::AgentError;

    const FLAGS: u32 = CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN;

    /// Encrypts `plaintext` for this machine.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Runtime`] when DPAPI refuses, which means the
    /// machine's key material is unavailable.
    pub fn seal(plaintext: &[u8]) -> Result<Vec<u8>, AgentError> {
        if plaintext.is_empty() {
            return Err(AgentError::Runtime(
                "refusing to seal an empty secret".to_owned(),
            ));
        }

        let input = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(plaintext.len())
                .map_err(|_| AgentError::Runtime("secret is too large for DPAPI".to_owned()))?,
            pbData: plaintext.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB::default();

        // SAFETY: `input` points at a live slice for the duration of the call
        // and `output` is a valid local; DPAPI only writes through `pdataout`.
        let status =
            unsafe { CryptProtectData(&input, None, None, None, None, FLAGS, &mut output) };
        status.map_err(|error| AgentError::Runtime(format!("CryptProtectData failed: {error}")))?;

        // SAFETY: on success DPAPI allocated `cbData` bytes at `pbData` with
        // LocalAlloc, which is what LocalFree expects.
        let sealed =
            unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
        // SAFETY: the allocation is no longer referenced after the copy above.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        }
        Ok(sealed)
    }

    /// Decrypts a blob produced by [`seal`] on this machine.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Runtime`] when the blob was produced on another
    /// machine, has been altered, or the machine's keys changed.
    pub fn unseal(blob: &[u8]) -> Result<Vec<u8>, AgentError> {
        if blob.is_empty() {
            return Err(AgentError::Runtime("credential file is empty".to_owned()));
        }

        let input = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(blob.len())
                .map_err(|_| AgentError::Runtime("credential file is too large".to_owned()))?,
            pbData: blob.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB::default();

        // SAFETY: same contract as in `seal`.
        let status =
            unsafe { CryptUnprotectData(&input, None, None, None, None, FLAGS, &mut output) };
        status.map_err(|error| {
            AgentError::Runtime(format!(
                "CryptUnprotectData failed (the credential was sealed on another machine or is \
                 corrupt): {error}"
            ))
        })?;

        // SAFETY: as in `seal`, the result is a LocalAlloc'd buffer of cbData bytes.
        let opened =
            unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
        // SAFETY: the allocation is no longer referenced after the copy above.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        }
        Ok(opened)
    }
}

#[cfg(not(windows))]
mod imp {
    use crate::error::AgentError;

    /// DPAPI exists only on Windows.
    ///
    /// # Errors
    ///
    /// Always returns [`AgentError::Runtime`] on another platform.
    pub fn seal(_plaintext: &[u8]) -> Result<Vec<u8>, AgentError> {
        Err(AgentError::Runtime(
            "DPAPI is only available on Windows".to_owned(),
        ))
    }

    /// DPAPI exists only on Windows.
    ///
    /// # Errors
    ///
    /// Always returns [`AgentError::Runtime`] on another platform.
    pub fn unseal(_blob: &[u8]) -> Result<Vec<u8>, AgentError> {
        Err(AgentError::Runtime(
            "DPAPI is only available on Windows".to_owned(),
        ))
    }
}

pub use imp::{seal, unseal};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_secret_round_trips_and_is_not_plaintext() {
        let secret = b"krida-credential-0123456789abcdef";
        let sealed = seal(secret).expect("seal");
        assert_ne!(sealed, secret, "the ciphertext must differ from the secret");
        assert!(
            !sealed.windows(secret.len()).any(|window| window == secret),
            "the plaintext must not appear inside the ciphertext"
        );
        assert_eq!(unseal(&sealed).expect("unseal"), secret);
    }

    #[test]
    fn sealing_twice_produces_different_ciphertext() {
        // DPAPI includes a random salt per call, so two seals of the same secret
        // must not be equal; otherwise the store would leak equality.
        let secret = b"same secret";
        let first = seal(secret).expect("seal");
        let second = seal(secret).expect("seal");
        assert_ne!(first, second);
    }

    #[test]
    fn a_modified_blob_is_rejected() {
        let mut sealed = seal(b"credential").expect("seal");
        let last = sealed.len() - 1;
        sealed[last] ^= 0xFF;
        assert!(unseal(&sealed).is_err(), "tampering must not decrypt");
    }

    #[test]
    fn an_empty_secret_is_refused() {
        assert!(seal(b"").is_err());
        assert!(unseal(b"").is_err());
    }
}
