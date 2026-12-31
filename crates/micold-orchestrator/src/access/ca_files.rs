//! The CA's files under `<data_dir>/ca/` (#1729, FR-004, research R3): `ca.key` (PKCS#8 PEM,
//! 0600), `ca.crt` (PEM) and the enrollment listener's `server.crt` / `server.key`. The directory
//! is 0700. The CA key lives here and nowhere else: never in the SQL store, a log line, an API
//! reply or an audit row, so a database backup never holds it.
//!
//! The first start creates the CA; every later start loads it, so the fingerprint daemons pin
//! (`ca_sha256`) is stable. The server certificate is reissued when it enters the last third of its
//! lifetime or no longer names the configured host.

use std::io;
use std::path::{Path, PathBuf};

use micold_core::access::ca::{BuiltinCa, CaError, CertLifetime, CertificateAuthority};
use micold_core::platform::owner_only;
use x509_parser::prelude::{FromDer, X509Certificate};

/// The directory under the data directory that holds the CA.
pub const CA_DIR: &str = "ca";
const CA_KEY: &str = "ca.key";
const CA_CERT: &str = "ca.crt";
const SERVER_CERT: &str = "server.crt";
const SERVER_KEY: &str = "server.key";

/// The CA and what the enrollment listener serves with.
pub struct CaMaterial {
    /// The CA, loaded or newly created.
    pub ca: BuiltinCa,
    /// The server certificate followed by the CA certificate, PEM: the chain a client verifies
    /// against the pinned CA, or against a fingerprint when it has no CA file yet.
    pub server_chain_pem: String,
    /// The server key, PKCS#8 PEM.
    pub server_key_pem: String,
}

impl std::fmt::Debug for CaMaterial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CaMaterial({})", self.ca.fingerprint())
    }
}

/// The directory the CA lives in.
pub fn ca_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(CA_DIR)
}

fn failed(error: CaError) -> io::Error {
    io::Error::other(format!("the enrollment CA failed: {error}"))
}

fn read_if_present(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Load the CA under `data_dir`, creating it (and the 0700 directory) on first use, and make sure
/// the server certificate for `host` is current at `now` (Unix seconds).
pub fn load_or_create(
    data_dir: &Path,
    host: &str,
    lifetime: CertLifetime,
    now: u64,
) -> io::Result<CaMaterial> {
    let dir = ca_dir(data_dir);
    owner_only::ensure_dir(&dir)?;
    let ca = match (
        read_if_present(&dir.join(CA_CERT))?,
        read_if_present(&dir.join(CA_KEY))?,
    ) {
        (Some(cert), Some(key)) => BuiltinCa::load(&cert, &key).map_err(failed)?,
        (None, None) => {
            let (ca, key) = BuiltinCa::generate(now).map_err(failed)?;
            // The key first: a CA certificate without its key is the state to avoid.
            owner_only::write(&dir, CA_KEY, BuiltinCa::key_pem(&key).as_bytes())?;
            owner_only::write(&dir, CA_CERT, ca.ca_certificate().as_bytes())?;
            ca
        }
        _ => {
            return Err(io::Error::other(format!(
                "{} holds only one of {CA_CERT} and {CA_KEY}; restore both from a backup \
                 (docs/admin-guide/kubernetes-install.md) rather than let a new CA replace it",
                dir.display()
            )))
        }
    };
    let current = match (
        read_if_present(&dir.join(SERVER_CERT))?,
        read_if_present(&dir.join(SERVER_KEY))?,
    ) {
        (Some(cert), Some(key)) if server_cert_is_current(&cert, host, now) => Some((cert, key)),
        _ => None,
    };
    let (server_cert, server_key) = match current {
        Some(pair) => pair,
        None => {
            let (cert, key) = ca.issue_server(host, lifetime, now).map_err(failed)?;
            owner_only::write(&dir, SERVER_KEY, key.as_bytes())?;
            owner_only::write(&dir, SERVER_CERT, cert.as_bytes())?;
            (cert, key)
        }
    };
    Ok(CaMaterial {
        server_chain_pem: format!("{server_cert}{}", ca.ca_certificate()),
        server_key_pem: server_key,
        ca,
    })
}

/// Whether `cert_pem` names `host`, is valid at `now` and has more than a third of its lifetime
/// left.
fn server_cert_is_current(cert_pem: &str, host: &str, now: u64) -> bool {
    let Ok((_, pem)) = x509_parser::pem::parse_x509_pem(cert_pem.as_bytes()) else {
        return false;
    };
    let Ok((_, cert)) = X509Certificate::from_der(&pem.contents) else {
        return false;
    };
    let validity = cert.validity();
    let (from, to) = (
        u64::try_from(validity.not_before.timestamp()).unwrap_or(0),
        u64::try_from(validity.not_after.timestamp()).unwrap_or(0),
    );
    let renew_at = to.saturating_sub((to.saturating_sub(from)) / 3);
    let names_host = cert
        .subject_alternative_name()
        .ok()
        .flatten()
        .is_some_and(|san| {
            san.value.general_names.iter().any(|name| match name {
                x509_parser::extensions::GeneralName::DNSName(dns) => *dns == host,
                x509_parser::extensions::GeneralName::IPAddress(bytes) => {
                    host.parse::<std::net::IpAddr>().is_ok_and(|ip| match ip {
                        std::net::IpAddr::V4(v4) => v4.octets()[..] == **bytes,
                        std::net::IpAddr::V6(v6) => v6.octets()[..] == **bytes,
                    })
                }
                _ => false,
            })
        });
    names_host && from <= now && now < renew_at
}
