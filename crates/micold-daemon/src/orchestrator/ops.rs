//! The orchestrator's ops listener (#1981, FR-006): `GET /healthz` answers whenever the process
//! does, `GET /readyz` once the registry is loaded and the link listener is bound. Bound only when
//! `--ops-addr` is given. Hand-written HTTP/1.1, one request per connection, plain text,
//! `Connection: close` (contracts/ops-http.md). `GET /metrics` renders the orchestrator's
//! metrics as Prometheus text (#1742, FR-001, contracts/metrics.md); no other listener serves it.

use std::borrow::Cow;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use micold_core::orchestrator::metrics::Metrics;

/// What `/readyz` waits for.
#[derive(Debug, Default)]
pub struct Readiness {
    registry_loaded: AtomicBool,
    link_bound: AtomicBool,
    /// The orchestrator got its stop signal: not ready from then on (#1742, FR-007).
    draining: AtomicBool,
}

impl Readiness {
    /// The registry has been loaded from the store.
    pub fn set_registry_loaded(&self) {
        self.registry_loaded.store(true, Ordering::Release);
    }

    /// The link listener is bound.
    pub fn set_link_bound(&self) {
        self.link_bound.store(true, Ordering::Release);
    }

    /// The stop signal arrived: `/readyz` fails from now on, `/metrics` keeps answering.
    pub fn set_draining(&self) {
        self.draining.store(true, Ordering::Release);
    }

    /// Both are done, and no stop signal has arrived.
    pub fn is_ready(&self) -> bool {
        self.registry_loaded.load(Ordering::Acquire)
            && self.link_bound.load(Ordering::Acquire)
            && !self.draining.load(Ordering::Acquire)
    }
}

/// The longest request head read; a longer one is answered 400.
const MAX_HEAD: usize = 8 * 1024;
/// How long a peer may take to send its request head.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// The `Content-Type` of every answer but `/metrics`.
const PLAIN: &str = "text/plain";
/// The `Content-Type` of `/metrics`: Prometheus text exposition 0.0.4.
pub const METRICS_CONTENT_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";

/// Serve `listener` until the future is dropped; each connection runs on its own task.
/// `/metrics` renders `metrics`.
pub async fn serve_ops(
    listener: TcpListener,
    readiness: Arc<Readiness>,
    metrics: Arc<Metrics>,
) -> io::Result<()> {
    serve_ops_with(listener, readiness, metrics, READ_TIMEOUT).await
}

/// [`serve_ops`] with `read_timeout` for the request head (tests shorten it).
async fn serve_ops_with(
    listener: TcpListener,
    readiness: Arc<Readiness>,
    metrics: Arc<Metrics>,
    read_timeout: Duration,
) -> io::Result<()> {
    loop {
        let (stream, _) = match listener.accept().await {
            Ok(conn) => conn,
            Err(e) => {
                tracing::warn!(error = %e, "ops accept failed");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let readiness = Arc::clone(&readiness);
        let metrics = Arc::clone(&metrics);
        tokio::spawn(async move {
            let _ = answer(stream, &readiness, &metrics, read_timeout).await;
        });
    }
}

async fn answer(
    mut stream: TcpStream,
    readiness: &Readiness,
    metrics: &Metrics,
    read_timeout: Duration,
) -> io::Result<()> {
    let plain = |(status, body): (&'static str, &'static str)| (status, PLAIN, Cow::Borrowed(body));
    let (status, content_type, body) =
        match tokio::time::timeout(read_timeout, read_head(&mut stream)).await {
            Err(_) => plain(("408 Request Timeout", "request timeout")),
            Ok(Ok(Some(line))) if is_metrics_get(&line) => {
                ("200 OK", METRICS_CONTENT_TYPE, Cow::Owned(metrics.render()))
            }
            Ok(Ok(Some(line))) => plain(respond(&line, readiness)),
            Ok(Ok(None)) => plain(("400 Bad Request", "bad request")),
            Ok(Err(e)) => return Err(e),
        };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await
}

/// The request line, once the whole head has arrived; `None` for a head too long or not UTF-8.
async fn read_head(stream: &mut TcpStream) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        if buf.len() + n > MAX_HEAD {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let Ok(text) = std::str::from_utf8(&buf) else {
        return Ok(None);
    };
    Ok(text.lines().next().map(str::to_owned))
}

/// The method and the path without its query, of `request_line`.
fn method_and_path(request_line: &str) -> Option<(&str, &str)> {
    let mut parts = request_line.split_whitespace();
    let (method, path) = (parts.next()?, parts.next()?);
    Some((method, path.split('?').next().unwrap_or(path)))
}

/// `GET /metrics`, the one answer whose body is not static.
fn is_metrics_get(request_line: &str) -> bool {
    method_and_path(request_line) == Some(("GET", "/metrics"))
}

/// The status and body for `request_line`, other than `GET /metrics`.
fn respond(request_line: &str, readiness: &Readiness) -> (&'static str, &'static str) {
    let Some((method, path)) = method_and_path(request_line) else {
        return ("400 Bad Request", "bad request");
    };
    match (method, path) {
        ("GET", "/healthz") => ("200 OK", "ok"),
        ("GET", "/readyz") if readiness.is_ready() => ("200 OK", "ready"),
        ("GET", "/readyz") => ("503 Service Unavailable", "not ready"),
        (_, "/healthz" | "/readyz" | "/metrics") => {
            ("405 Method Not Allowed", "method not allowed")
        }
        _ => ("404 Not Found", "not found"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Send `request` raw to `addr`; the whole response as text.
    pub(crate) async fn raw(addr: std::net::SocketAddr, request: &str) -> String {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).await.unwrap();
        out
    }

    pub(crate) async fn get(addr: std::net::SocketAddr, path: &str) -> String {
        raw(addr, &format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n")).await
    }

    async fn started_with(read_timeout: Duration) -> (std::net::SocketAddr, Arc<Readiness>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let readiness = Arc::new(Readiness::default());
        tokio::spawn(serve_ops_with(
            listener,
            Arc::clone(&readiness),
            Arc::default(),
            read_timeout,
        ));
        (addr, readiness)
    }

    async fn started() -> (std::net::SocketAddr, Arc<Readiness>) {
        started_with(READ_TIMEOUT).await
    }

    /// A head past the limit is 400; exactly one byte over, so the server has read everything
    /// sent and closes cleanly.
    #[tokio::test]
    async fn an_oversized_head_is_refused() {
        let (addr, _readiness) = started().await;
        let long = format!("GET /{}", "a".repeat(MAX_HEAD - 4));
        assert_eq!(long.len(), MAX_HEAD + 1);
        let response = raw(addr, &long).await;
        assert!(response.starts_with("HTTP/1.1 400 "), "{response}");
    }

    /// A peer that never finishes its head is answered 408 and closed.
    #[tokio::test]
    async fn a_slow_head_times_out_with_408() {
        let (addr, _readiness) = started_with(Duration::from_millis(100)).await;
        let response = raw(addr, "GET /healthz HTTP/1.1\r\n").await;
        assert!(response.starts_with("HTTP/1.1 408 "), "{response}");
        assert!(response.contains("Connection: close"), "{response}");
    }

    #[tokio::test]
    async fn healthz_answers_at_once() {
        let (addr, _readiness) = started().await;
        let response = get(addr, "/healthz").await;
        assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
        assert!(response.contains("\r\nConnection: close\r\n"), "{response}");
        assert!(response.ends_with("\r\n\r\nok"), "{response}");
    }

    #[tokio::test]
    async fn readyz_waits_for_both_flags() {
        let (addr, readiness) = started().await;
        let not_ready = get(addr, "/readyz").await;
        assert!(not_ready.starts_with("HTTP/1.1 503 "), "{not_ready}");
        assert!(not_ready.ends_with("not ready"), "{not_ready}");
        readiness.set_registry_loaded();
        assert!(get(addr, "/readyz").await.starts_with("HTTP/1.1 503 "));
        readiness.set_link_bound();
        let ready = get(addr, "/readyz").await;
        assert!(ready.starts_with("HTTP/1.1 200 OK\r\n"), "{ready}");
        assert!(ready.ends_with("\r\n\r\nready"), "{ready}");
    }

    /// #1742 (US3.1): once draining, `/readyz` is 503 and `/healthz` and `/metrics` still answer.
    #[tokio::test]
    async fn readyz_fails_while_draining_and_the_rest_keeps_answering() {
        let (addr, readiness) = started().await;
        readiness.set_registry_loaded();
        readiness.set_link_bound();
        assert!(get(addr, "/readyz").await.starts_with("HTTP/1.1 200 "));
        readiness.set_draining();
        assert!(get(addr, "/readyz").await.starts_with("HTTP/1.1 503 "));
        assert!(get(addr, "/healthz").await.starts_with("HTTP/1.1 200 "));
        assert!(get(addr, "/metrics").await.starts_with("HTTP/1.1 200 "));
    }

    #[tokio::test]
    async fn readyz_needs_the_registry_too() {
        let (addr, readiness) = started().await;
        readiness.set_link_bound();
        assert!(get(addr, "/readyz?x=1").await.starts_with("HTTP/1.1 503 "));
    }

    #[tokio::test]
    async fn other_paths_and_methods_and_garbage() {
        let (addr, _readiness) = started().await;
        assert!(get(addr, "/other").await.starts_with("HTTP/1.1 404 "));
        let post = raw(addr, "POST /healthz HTTP/1.1\r\n\r\n").await;
        assert!(post.starts_with("HTTP/1.1 405 "), "{post}");
        assert!(post.contains("Connection: close"), "{post}");
        assert!(raw(addr, "\r\n\r\n").await.starts_with("HTTP/1.1 400 "));
    }

    /// #1742 (FR-001): `/metrics` is the rendered text, typed as Prometheus exposition 0.0.4.
    #[tokio::test]
    async fn metrics_answers_200_with_the_rendered_text() {
        let (addr, _readiness) = started().await;
        let response = get(addr, "/metrics").await;
        assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
        assert!(
            response.contains("\r\nContent-Type: text/plain; version=0.0.4; charset=utf-8\r\n"),
            "{response}"
        );
        assert!(
            response.ends_with(&format!("\r\n\r\n{}", Metrics::default().render())),
            "{response}"
        );
        let post = raw(addr, "POST /metrics HTTP/1.1\r\n\r\n").await;
        assert!(post.starts_with("HTTP/1.1 405 "), "{post}");
    }
}
