//! The orchestrator's TLS WebSocket listener for daemon links (#1730, contracts/link-carrier.md):
//! TCP accept, a TLS handshake that requires a client certificate chaining to `client_ca_file`
//! (FR-002), the `/link` upgrade with subprotocol `micold-link`, then the link protocol over
//! [`WsStream`] (FR-005). The server configuration is rebuilt when a file changes on disk, so a
//! renewed certificate or CA takes effect at the next handshake without a restart (FR-010).

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use micold_core::access::revocation::RevocationSource;
use rustls::server::WebPkiClientVerifier;
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};

use super::link;
use crate::platform::config::LinkListenerSettings;
use crate::platform::runtime::Shared;
use micold_daemon::fleet::carrier::tls_files::{read_certs, read_key, read_roots, ring_provider};
use micold_daemon::fleet::carrier::ws_stream::{CLOSE_GOING_AWAY, LINK_PATH, LINK_SUBPROTOCOL};
use micold_daemon::fleet::carrier::WsStream;

/// The longest a TLS handshake and upgrade may take.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// A file's modification time and length: a change of either rebuilds the configuration.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// The server configuration from the listener's files, rebuilt when one of them changes.
pub struct ServerConfigCache {
    files: [PathBuf; 3],
    cached: Mutex<Option<([Stamp; 3], Arc<rustls::ServerConfig>)>>,
}

impl ServerConfigCache {
    /// A cache over `settings`' certificate, key and client CA files.
    pub fn new(settings: &LinkListenerSettings) -> Self {
        Self {
            files: [
                settings.cert_file.clone(),
                settings.key_file.clone(),
                settings.client_ca_file.clone(),
            ],
            cached: Mutex::new(None),
        }
    }

    /// The configuration for the files as they are now on disk.
    pub fn current(&self) -> io::Result<Arc<rustls::ServerConfig>> {
        let stamps = self.files.each_ref().map(|path| stamp(path));
        if let Some((seen, config)) = self
            .cached
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            if *seen == stamps {
                return Ok(Arc::clone(config));
            }
        }
        // Built outside the lock: a burst of handshakes after a renewal does not queue on it.
        let config = Arc::new(self.build()?);
        *self.cached.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((stamps, Arc::clone(&config)));
        Ok(config)
    }

    fn build(&self) -> io::Result<rustls::ServerConfig> {
        let [cert_file, key_file, client_ca_file] = &self.files;
        let roots = read_roots(client_ca_file)?;
        let verifier = WebPkiClientVerifier::builder_with_provider(roots, ring_provider())
            .build()
            .map_err(io::Error::other)?;
        let mut config = rustls::ServerConfig::builder_with_provider(ring_provider())
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .with_client_cert_verifier(verifier)
            .with_single_cert(read_certs(cert_file)?, read_key(key_file)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(config)
    }
}

/// The bound listener, its files and the revocation source its links are checked against.
pub struct LinkListener {
    listener: TcpListener,
    configs: Arc<ServerConfigCache>,
    revocations: Option<Arc<dyn RevocationSource>>,
    /// The drain: after the first stop signal no link is accepted, and each open TLS link is
    /// closed 1012 (#1742, FR-007). The orchestrator sets it to its own when it serves.
    pub shutdown: crate::platform::shutdown::Shutdown,
}

impl LinkListener {
    /// Bind `settings.listen`; the files must load now, so a bad one fails the start.
    pub async fn bind(settings: &LinkListenerSettings) -> io::Result<Self> {
        let configs = Arc::new(ServerConfigCache::new(settings));
        configs
            .current()
            .map_err(|e| io::Error::new(e.kind(), format!("the link listener's TLS files: {e}")))?;
        let listener = TcpListener::bind(settings.listen).await.map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("cannot bind the link listener on {}: {e}", settings.listen),
            )
        })?;
        Ok(Self {
            listener,
            configs,
            revocations: None,
            shutdown: crate::platform::shutdown::Shutdown::default(),
        })
    }

    /// Check each link's certificate against `source` (FR-009).
    pub fn with_revocations(self, source: Arc<dyn RevocationSource>) -> Self {
        Self {
            revocations: Some(source),
            ..self
        }
    }

    /// The bound address.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Serve links into `shared` until the future is dropped.
    pub(crate) async fn serve(self, shared: Arc<Shared>) {
        if let Some(source) = self.revocations {
            let _ = shared.revocations.set(source);
        }
        let shutdown = self.shutdown.clone();
        loop {
            let (stream, peer) = tokio::select! {
                () = shutdown.token().cancelled() => return,
                accepted = self.listener.accept() => match accepted {
                    Ok(conn) => conn,
                    Err(e) => {
                        tracing::warn!(error = %e, "link listener accept failed");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                },
            };
            let (configs, shared) = (Arc::clone(&self.configs), Arc::clone(&shared));
            // Tracked: the drain waits for the link to say goodbye and close.
            tokio::spawn(shutdown.links_tracker().track_future(async move {
                if let Err(e) = connection(stream, &configs, shared).await {
                    tracing::debug!(peer = %peer, error = %e, "daemon link over TLS ended");
                }
            }));
        }
    }
}

/// The plain HTTP answer `status`, refusing the upgrade.
fn refusal(status: StatusCode, body: &str) -> ErrorResponse {
    let mut response = ErrorResponse::new(Some(body.to_owned()));
    *response.status_mut() = status;
    response
}

/// The upgrade check: path `/link` (else 404) and subprotocol `micold-link` (else 400).
// The signature is tungstenite's: its `ErrorResponse` is the plain HTTP refusal.
#[allow(clippy::result_large_err)]
fn check_upgrade(request: &Request, mut response: Response) -> Result<Response, ErrorResponse> {
    if request.uri().path() != LINK_PATH {
        return Err(refusal(StatusCode::NOT_FOUND, "not found"));
    }
    let offered = request
        .headers()
        .get_all("sec-websocket-protocol")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|p| p.trim() == LINK_SUBPROTOCOL);
    if !offered {
        return Err(refusal(
            StatusCode::BAD_REQUEST,
            "the micold-link subprotocol is required",
        ));
    }
    response.headers_mut().insert(
        "sec-websocket-protocol",
        HeaderValue::from_static(LINK_SUBPROTOCOL),
    );
    Ok(response)
}

async fn connection(
    stream: TcpStream,
    configs: &ServerConfigCache,
    shared: Arc<Shared>,
) -> io::Result<()> {
    let config = configs.current().inspect_err(|e| {
        tracing::warn!(error = %e, "link listener TLS files unusable; connection refused");
    })?;
    let (tls, certificate) = tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
        let tls = TlsAcceptor::from(config).accept(stream).await?;
        // The verifier requires a certificate: a handshake that completed has one.
        let certificate = tls
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|chain| chain.first())
            .map(|der| der.as_ref().to_vec())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::PermissionDenied, "no client certificate")
            })?;
        Ok::<_, io::Error>((tls, certificate))
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "TLS handshake timed out"))??;
    let socket = tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        tokio_tungstenite::accept_hdr_async(tls, check_upgrade),
    )
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "link upgrade timed out"))?
    .map_err(io::Error::other)?;
    // Closed 1012 when the link ends because of the drain: the daemon redials at once.
    let stream = WsStream::new(socket).closing_with(CLOSE_GOING_AWAY, "going_away");
    link::serve_tls_connection(shared, stream, certificate).await
}

#[cfg(test)]
mod tests {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;

    use super::*;

    fn request(path: &str, protocol: Option<&str>) -> Request {
        let mut request = format!("wss://o{path}").into_client_request().unwrap();
        if let Some(protocol) = protocol {
            request.headers_mut().insert(
                "sec-websocket-protocol",
                HeaderValue::from_str(protocol).unwrap(),
            );
        }
        request.map(|_| ())
    }

    #[test]
    fn the_upgrade_needs_the_link_path_and_subprotocol() {
        let ok = check_upgrade(&request("/link", Some("micold-link")), Response::new(())).unwrap();
        assert_eq!(ok.headers()["sec-websocket-protocol"], LINK_SUBPROTOCOL);
        let other = check_upgrade(&request("/api/ws", Some("micold-link")), Response::new(()));
        assert_eq!(other.unwrap_err().status(), StatusCode::NOT_FOUND);
        let bare = check_upgrade(&request("/link", None), Response::new(()));
        assert_eq!(bare.unwrap_err().status(), StatusCode::BAD_REQUEST);
    }
}
