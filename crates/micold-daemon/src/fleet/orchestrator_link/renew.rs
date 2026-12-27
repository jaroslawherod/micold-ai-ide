//! The daemon's certificate on the orchestrator link (#1729 M2): the proof of key possession at
//! connect (R12), the pinned CA (FR-017) and renewal over the link two thirds into the lifetime,
//! retried with backoff (FR-011). A renewed certificate is checked against the pinned CA and the
//! new key before its files are swapped; the link and its sessions stay up (SC-002).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use micold_core::access::ca::renewal_due;
use micold_core::access::enroll::{sign_proof, sign_readmission};
use micold_core::fleet::announce::{CertChallenge, CertProof};
use micold_core::platform::daemon_config::DaemonConfig;
use micold_core::platform::owner_only;
use rcgen::{CertificateParams, DistinguishedName, KeyPair, PKCS_ECDSA_P256_SHA256};
use sha2::{Digest, Sha256};
use x509_parser::certificate::X509Certificate;
use x509_parser::prelude::FromDer;

/// The first wait after a refused or unanswered renewal; doubled up to [`MAX_BACKOFF`].
pub const FIRST_BACKOFF: Duration = Duration::from_secs(1);
/// The longest wait between renewal attempts.
pub const MAX_BACKOFF: Duration = Duration::from_secs(300);

/// Where the key and the certificate are kept, so a renewal survives a restart.
#[derive(Debug, Clone)]
pub struct CertPaths {
    /// The private key, PEM, 0600.
    pub key: PathBuf,
    /// The certificate, PEM.
    pub cert: PathBuf,
}

struct Material {
    key_pem: String,
    cert_pem: String,
    not_before: u64,
    not_after: u64,
}

/// This daemon's enrolled certificate, its key and the CA it pins.
pub struct LinkCert {
    paths: Option<CertPaths>,
    ca_der: Vec<u8>,
    ca_sha256: String,
    material: Mutex<Material>,
    backoff: Mutex<Duration>,
}

impl std::fmt::Debug for LinkCert {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkCert")
            .field("ca_sha256", &self.ca_sha256)
            .field("key", &"<redacted>")
            .finish_non_exhaustive()
    }
}

fn invalid(why: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

fn der_of(pem: &str) -> Option<Vec<u8>> {
    micold_core::access::enroll::certificate_der(pem.as_bytes())
}

fn validity(cert_der: &[u8]) -> io::Result<(u64, u64)> {
    let (_, cert) = X509Certificate::from_der(cert_der).map_err(invalid)?;
    let secs = |t: i64| u64::try_from(t).unwrap_or(0);
    Ok((
        secs(cert.validity().not_before.timestamp()),
        secs(cert.validity().not_after.timestamp()),
    ))
}

impl LinkCert {
    /// The certificate `[orchestrator]` names with `cert_file`, `key_file` and `ca_file`, when all
    /// three are set; `Ok(None)` when they are not.
    pub fn from_config(config: &DaemonConfig) -> io::Result<Option<Self>> {
        let Some(o) = &config.orchestrator else {
            return Ok(None);
        };
        let (Some(key), Some(cert), Some(ca)) = (&o.key_file, &o.cert_file, &o.ca_file) else {
            return Ok(None);
        };
        Self::load(key.path(), cert.path(), ca.path()).map(Some)
    }

    /// Read the key, the certificate and the CA from their files; renewals are written back.
    pub fn load(key: &Path, cert: &Path, ca: &Path) -> io::Result<Self> {
        let read = |path: &Path| {
            std::fs::read_to_string(path)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
        };
        let mut loaded = Self::from_pem(&read(key)?, &read(cert)?, &read(ca)?)?;
        loaded.paths = Some(CertPaths {
            key: key.to_path_buf(),
            cert: cert.to_path_buf(),
        });
        Ok(loaded)
    }

    /// From PEM text, kept in memory only (tests).
    pub fn from_pem(key_pem: &str, cert_pem: &str, ca_pem: &str) -> io::Result<Self> {
        let ca_der = der_of(ca_pem).ok_or_else(|| invalid("the CA file holds no certificate"))?;
        let cert_der =
            der_of(cert_pem).ok_or_else(|| invalid("the certificate file holds no certificate"))?;
        KeyPair::from_pem(key_pem).map_err(invalid)?;
        let (not_before, not_after) = validity(&cert_der)?;
        let ca_sha256 = micold_core::platform::protocol::hashing::hex(&Sha256::digest(&ca_der));
        Ok(Self {
            paths: None,
            ca_der,
            ca_sha256,
            material: Mutex::new(Material {
                key_pem: key_pem.to_owned(),
                cert_pem: cert_pem.to_owned(),
                not_before,
                not_after,
            }),
            backoff: Mutex::new(FIRST_BACKOFF),
        })
    }

    fn material(&self) -> MutexGuard<'_, Material> {
        self.material.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The certificate in use, PEM.
    pub fn certificate_pem(&self) -> String {
        self.material().cert_pem.clone()
    }

    /// When the certificate in use expires, Unix seconds.
    pub fn not_after(&self) -> u64 {
        self.material().not_after
    }

    /// When the certificate in use is due for renewal, Unix seconds.
    pub fn renewal_due(&self) -> u64 {
        let material = self.material();
        renewal_due(material.not_before, material.not_after)
    }

    /// Answer the orchestrator's challenge. Refused when the challenge names another CA than the
    /// pinned one: this daemon does not link to an orchestrator of another CA (FR-017).
    pub fn proof(&self, challenge: &CertChallenge) -> io::Result<CertProof> {
        if !challenge
            .orchestrator_id
            .eq_ignore_ascii_case(&self.ca_sha256)
        {
            return Err(invalid("the orchestrator is not of the pinned CA"));
        }
        let nonce = decode_hex(&challenge.nonce).ok_or_else(|| invalid("a bad nonce"))?;
        let material = self.material();
        let signature =
            sign_proof(&material.key_pem, &nonce, &challenge.orchestrator_id).map_err(invalid)?;
        Ok(CertProof {
            cert_pem: material.cert_pem.clone(),
            signature: STANDARD.encode(signature),
        })
    }

    /// The proof, base64, that this daemon holds the key of its expired certificate, for a return
    /// with `csr_pem` at `signed_at` (#3064).
    pub fn sign_return(&self, csr_pem: &str, signed_at: u64) -> io::Result<String> {
        let key = &self.material().key_pem;
        let signature =
            sign_readmission(key, csr_pem, &self.ca_sha256, signed_at).map_err(invalid)?;
        Ok(STANDARD.encode(signature))
    }

    /// A fresh key and a CSR for it, for the next renewal.
    pub fn new_request() -> io::Result<(KeyPair, String)> {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(invalid)?;
        let mut params = CertificateParams::new(Vec::<String>::new()).map_err(invalid)?;
        params.distinguished_name = DistinguishedName::new();
        let csr = params
            .serialize_request(&key)
            .and_then(|csr| csr.pem())
            .map_err(invalid)?;
        Ok((key, csr))
    }

    /// Take a renewed certificate for `key`: it must chain to the pinned CA and be for `key`
    /// (FR-017). The files are written before the certificate is used, the key first.
    pub fn accept(&self, key: &KeyPair, certificate_pem: &str) -> io::Result<()> {
        let cert_der = der_of(certificate_pem)
            .ok_or_else(|| invalid("the renewed certificate is not a certificate"))?;
        let (_, cert) = X509Certificate::from_der(&cert_der).map_err(invalid)?;
        let (_, ca) = X509Certificate::from_der(&self.ca_der).map_err(invalid)?;
        if cert.verify_signature(Some(ca.public_key())).is_err() {
            return Err(invalid("the renewed certificate is not of the pinned CA"));
        }
        if cert.public_key().subject_public_key.data.as_ref() != key.public_key_raw() {
            return Err(invalid("the renewed certificate is not for the new key"));
        }
        let (not_before, not_after) = validity(&cert_der)?;
        let key_pem = key.serialize_pem();
        if let Some(paths) = &self.paths {
            // Both are written aside first; only when both are on disk do they replace the pair,
            // so a failed write never leaves a key beside a certificate that is not for it.
            let (key_next, cert_next) = (next_to(&paths.key), next_to(&paths.cert));
            write(&key_next, key_pem.as_bytes())?;
            write(&cert_next, certificate_pem.as_bytes())?;
            std::fs::rename(&key_next, &paths.key)?;
            std::fs::rename(&cert_next, &paths.cert)?;
        }
        *self.material() = Material {
            key_pem,
            cert_pem: certificate_pem.to_owned(),
            not_before,
            not_after,
        };
        *self.backoff.lock().unwrap_or_else(PoisonError::into_inner) = FIRST_BACKOFF;
        Ok(())
    }

    /// The wait the next failed attempt would be followed by, without advancing it.
    pub fn peek_backoff(&self) -> Duration {
        *self.backoff.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The wait before the next attempt after a failed one; each call doubles the next.
    pub fn next_backoff(&self) -> Duration {
        let mut backoff = self.backoff.lock().unwrap_or_else(PoisonError::into_inner);
        let now = *backoff;
        *backoff = (now * 2).min(MAX_BACKOFF);
        now
    }
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let file = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid(format!("{} is not a file path", path.display())))?;
    owner_only::write(dir, file, bytes).map(drop)
}

/// `path` with `.next` appended: where a renewed file waits before it replaces `path`.
fn next_to(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".next");
    PathBuf::from(name)
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_decodes_and_refuses_odd_or_bad_text() {
        assert_eq!(decode_hex("00ff10"), Some(vec![0, 255, 16]));
        assert_eq!(decode_hex("0"), None);
        assert_eq!(decode_hex("zz"), None);
    }
}
