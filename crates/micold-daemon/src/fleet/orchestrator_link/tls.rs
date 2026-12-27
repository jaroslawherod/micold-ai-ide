//! The daemon's TLS WebSocket dial (#1730, contracts/link-carrier.md): `[orchestrator] url` over
//! TCP, TLS trusting only `ca_file` and presenting `cert_file`/`key_file` (FR-004), then the
//! `/link` upgrade with subprotocol `micold-link`. The files are read at every dial, so a renewal on
//! disk takes effect at the next one (FR-010). A certificate failure is told apart from an
//! unreachable orchestrator (FR-011).

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use micold_core::fleet::dial::TlsFailure;
use micold_core::platform::daemon_config::Orchestrator;
use rustls::pki_types::ServerName;
use rustls::{AlertDescription, CertificateError};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, Uri};

use crate::fleet::carrier::tls_files::{read_certs, read_key, read_roots, ring_provider};
use crate::fleet::carrier::ws_stream::{LINK_PATH, LINK_SUBPROTOCOL};
use crate::fleet::carrier::WsStream;

/// The longest a TCP connect, TLS handshake or upgrade may take.
const DIAL_TIMEOUT: Duration = Duration::from_secs(10);

/// Where and how to dial: the `[orchestrator]` table with a certificate pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsTarget {
    /// The URL's host, as the server certificate must name it.
    pub host: String,
    /// The port (443 when the URL names none).
    pub port: u16,
    /// The CA the server certificate must chain to.
    pub ca_file: PathBuf,
    /// Our client certificate chain.
    pub cert_file: PathBuf,
    /// Our private key.
    pub key_file: PathBuf,
    /// Where to ask for a new certificate once ours expired (#3064).
    pub enroll_url: Option<String>,
}

impl TlsTarget {
    /// The target `orchestrator` names, when it has a URL, a CA file and a certificate pair.
    pub fn of(orchestrator: &Orchestrator) -> Option<Self> {
        let uri: Uri = orchestrator.url.as_deref()?.parse().ok()?;
        if uri.scheme_str() != Some("https") {
            return None;
        }
        let host = uri.host()?.trim_start_matches('[').trim_end_matches(']');
        Some(Self {
            host: host.to_owned(),
            port: uri.port_u16().unwrap_or(443),
            ca_file: orchestrator.ca_file.as_ref()?.path().to_path_buf(),
            cert_file: orchestrator.cert_file.as_ref()?.path().to_path_buf(),
            key_file: orchestrator.key_file.as_ref()?.path().to_path_buf(),
            enroll_url: orchestrator.enroll_url.clone(),
        })
    }
}

/// Why a dial did not give a link carrier.
#[derive(Debug)]
pub enum DialError {
    /// TCP connect refused, timed out or the name did not resolve: not a TLS failure.
    Unreachable(io::Error),
    /// A certificate or credential failure.
    Tls(TlsFailure),
}

/// The TLS client configuration from `target`'s files, read now.
pub fn client_config(target: &TlsTarget) -> Result<rustls::ClientConfig, TlsFailure> {
    let bad = |path: &PathBuf, error: io::Error| {
        TlsFailure::BadCredentials(format!("{}: {error}", path.display()))
    };
    let roots = read_roots(&target.ca_file).map_err(|e| bad(&target.ca_file, e))?;
    let chain = read_certs(&target.cert_file).map_err(|e| bad(&target.cert_file, e))?;
    let key = read_key(&target.key_file).map_err(|e| bad(&target.key_file, e))?;
    let mut config = rustls::ClientConfig::builder_with_provider(ring_provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| TlsFailure::Other(e.to_string()))?
        .with_root_certificates(roots)
        .with_client_auth_cert(chain, key)
        .map_err(|e| TlsFailure::BadCredentials(format!("{}: {e}", target.key_file.display())))?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(config)
}

/// The failure a rustls error stands for (contracts/link-carrier.md, FR-011).
pub fn classify_tls(error: &rustls::Error) -> TlsFailure {
    match error {
        rustls::Error::InvalidCertificate(cert) => match cert {
            CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
                TlsFailure::Expired
            }
            // Another CA with the same name as the pinned one fails on the signature.
            CertificateError::UnknownIssuer | CertificateError::BadSignature => {
                TlsFailure::UnknownCa
            }
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
                TlsFailure::HostnameMismatch
            }
            other => TlsFailure::Other(format!("{other:?}")),
        },
        rustls::Error::AlertReceived(AlertDescription::CertificateExpired) => TlsFailure::Expired,
        rustls::Error::AlertReceived(AlertDescription::UnknownCA) => TlsFailure::UnknownCa,
        other => TlsFailure::Other(other.to_string()),
    }
}

/// The failure an I/O error stands for when it carries a rustls error; none for a plain I/O error
/// (a reset or a timeout: the orchestrator is unreachable, not refusing a certificate).
fn classify_io(error: &io::Error) -> Option<TlsFailure> {
    error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<rustls::Error>())
        .map(classify_tls)
}

/// Dial `target`: TCP, TLS with our certificate, then the `/link` upgrade.
pub async fn dial_tls_ws(target: &TlsTarget) -> Result<WsStream<TlsStream<TcpStream>>, DialError> {
    let config = client_config(target).map_err(DialError::Tls)?;
    let name = ServerName::try_from(target.host.clone())
        .map_err(|_| DialError::Tls(TlsFailure::Other(format!("bad host {}", target.host))))?;
    let timed_out = || io::Error::new(io::ErrorKind::TimedOut, "the dial timed out");
    let tcp = tokio::time::timeout(
        DIAL_TIMEOUT,
        TcpStream::connect((target.host.as_str(), target.port)),
    )
    .await
    .map_err(|_| DialError::Unreachable(timed_out()))?
    .map_err(DialError::Unreachable)?;
    let tls = tokio::time::timeout(
        DIAL_TIMEOUT,
        TlsConnector::from(Arc::new(config)).connect(name, tcp),
    )
    .await
    .map_err(|_| DialError::Unreachable(timed_out()))?
    .map_err(|e| match classify_io(&e) {
        Some(failure) => DialError::Tls(failure),
        None => DialError::Unreachable(e),
    })?;
    let url = format!(
        "wss://{}:{}{LINK_PATH}",
        authority_host(&target.host),
        target.port
    );
    let mut request = url
        .into_client_request()
        .map_err(|e| DialError::Tls(TlsFailure::Other(e.to_string())))?;
    request.headers_mut().insert(
        "Sec-WebSocket-Protocol",
        HeaderValue::from_static(LINK_SUBPROTOCOL),
    );
    let (socket, _) =
        tokio::time::timeout(DIAL_TIMEOUT, tokio_tungstenite::client_async(request, tls))
            .await
            .map_err(|_| DialError::Unreachable(timed_out()))?
            .map_err(|e| match e {
                // Our certificate refused by the server shows on the first read after the handshake.
                tokio_tungstenite::tungstenite::Error::Io(io) => match classify_io(&io) {
                    Some(failure) => DialError::Tls(failure),
                    None => DialError::Unreachable(io),
                },
                // An HTTP refusal, a missing subprotocol or a peer gone mid-upgrade: not a certificate
                // failure (FR-011), so the connect backoff applies.
                other => DialError::Unreachable(io::Error::other(other.to_string())),
            })?;
    Ok(WsStream::new(socket))
}

/// `host` as a URL authority: an IPv6 address in brackets.
fn authority_host(host: &str) -> String {
    if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use micold_core::platform::daemon_config::SecretPath;

    use super::*;

    fn orchestrator(url: &str, pair: bool) -> Orchestrator {
        Orchestrator {
            url: Some(url.to_owned()),
            ca_file: Some(SecretPath::new("/s/ca.pem")),
            cert_file: pair.then(|| SecretPath::new("/s/c.pem")),
            key_file: pair.then(|| SecretPath::new("/s/k.pem")),
            enrollment_token_file: None,
            ca_sha256: None,
            enroll_url: None,
        }
    }

    #[test]
    fn the_target_takes_host_and_port_from_the_url_and_needs_a_certificate_pair() {
        let target = TlsTarget::of(&orchestrator("https://orch.example:8443/x", true)).unwrap();
        assert_eq!((target.host.as_str(), target.port), ("orch.example", 8443));
        let default = TlsTarget::of(&orchestrator("https://[::1]", true)).unwrap();
        assert_eq!((default.host.as_str(), default.port), ("::1", 443));
        assert_eq!(authority_host(&default.host), "[::1]");
        assert_eq!(TlsTarget::of(&orchestrator("https://o", false)), None);
        assert_eq!(TlsTarget::of(&orchestrator("http://o", true)), None);
    }

    #[test]
    fn rustls_errors_map_to_the_contract_reasons() {
        let cases = [
            (
                rustls::Error::InvalidCertificate(CertificateError::Expired),
                TlsFailure::Expired,
            ),
            (
                rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer),
                TlsFailure::UnknownCa,
            ),
            (
                rustls::Error::InvalidCertificate(CertificateError::NotValidForName),
                TlsFailure::HostnameMismatch,
            ),
            (
                rustls::Error::AlertReceived(AlertDescription::CertificateExpired),
                TlsFailure::Expired,
            ),
            (
                rustls::Error::AlertReceived(AlertDescription::UnknownCA),
                TlsFailure::UnknownCa,
            ),
        ];
        for (error, failure) in cases {
            assert_eq!(classify_tls(&error), failure, "{error:?}");
        }
        assert!(matches!(
            classify_tls(&rustls::Error::AlertReceived(
                AlertDescription::BadCertificate
            )),
            TlsFailure::Other(_)
        ));
        let wrapped = io::Error::new(
            io::ErrorKind::InvalidData,
            rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer),
        );
        assert_eq!(classify_io(&wrapped), Some(TlsFailure::UnknownCa));
        assert_eq!(
            classify_io(&io::Error::from(io::ErrorKind::ConnectionReset)),
            None
        );
        assert_eq!(
            classify_tls(&rustls::Error::InvalidCertificate(
                CertificateError::BadSignature
            )),
            TlsFailure::UnknownCa
        );
    }

    #[test]
    fn a_missing_credential_file_is_bad_credentials_naming_it() {
        let target = TlsTarget::of(&orchestrator("https://o", true)).unwrap();
        match client_config(&target) {
            Err(TlsFailure::BadCredentials(detail)) => assert!(detail.contains("/s/ca.pem")),
            other => panic!("{other:?}"),
        }
    }
}
