//! #1742 M1 (T006, US1): `/metrics` on the ops listener reports the links, the clients, the bytes
//! and the sign-in refusals of the test traffic exactly; the client API port does not serve it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use micold_core::orchestrator::metrics::Metrics;
use micold_daemon::orchestrator::ops::{serve_ops, Readiness, METRICS_CONTENT_TYPE};
use micold_daemon::orchestrator::ws::ApiOptions;
use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use crate::history::catalog;
use crate::support::within;
use crate::ws_signin::{off, rig_with};
use crate::ws_support::{fast, Api};

/// An ops listener on loopback serving `metrics`.
async fn ops(metrics: &Arc<Metrics>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(serve_ops(
        listener,
        Arc::new(Readiness::default()),
        Arc::clone(metrics),
    ));
    addr
}

/// Plain HTTP: the server answers and closes.
const CLOSE: &str = "Connection: close";

/// A WebSocket upgrade: the client API port reads only these, and refuses the path before any
/// frame; a request without them is dropped unanswered.
const UPGRADE: &str = "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
                       Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==";

/// `request_line` with `headers` to `addr` as one HTTP/1.1 request: the status, the head and the
/// body.
async fn request(addr: SocketAddr, request_line: &str, headers: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let request = format!("{request_line}\r\nHost: h\r\n{headers}\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    within("the HTTP reply", stream.read_to_string(&mut reply))
        .await
        .unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap_or((&reply, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no HTTP status in {reply:?}"));
    (status, head.to_owned(), body.to_owned())
}

/// `GET /metrics` on `addr`: the body, after checking the status and the type.
async fn scrape(addr: SocketAddr) -> String {
    let (status, head, body) = request(addr, "GET /metrics HTTP/1.1", CLOSE).await;
    assert_eq!(status, 200, "{head}");
    assert!(
        head.contains(&format!("\r\nContent-Type: {METRICS_CONTENT_TYPE}")),
        "{head}"
    );
    body
}

/// The value of the sample `series` (name and labels, as rendered) in `text`.
fn value(text: &str, series: &str) -> u64 {
    text.lines()
        .find_map(|line| line.strip_prefix(series)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("no {series} in:\n{text}"))
        .parse()
        .unwrap()
}

/// Scrape `addr` until `series` reads `want`: a closed socket is counted down by its own task.
async fn until_reads(addr: SocketAddr, series: &str, want: u64) {
    for _ in 0..100 {
        if value(&scrape(addr).await, series) == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{series} never read {want}:\n{}", scrape(addr).await);
}

const LINKS: &str = "micold_orchestrator_linked_daemons";
const CLIENTS: &str = "micold_orchestrator_connected_clients";
const BYTES: [&str; 4] = [
    r#"micold_orchestrator_bytes_total{channel="link",direction="in"}"#,
    r#"micold_orchestrator_bytes_total{channel="link",direction="out"}"#,
    r#"micold_orchestrator_bytes_total{channel="client",direction="in"}"#,
    r#"micold_orchestrator_bytes_total{channel="client",direction="out"}"#,
];

/// An orchestrator whose client API and links count into the `metrics` its ops listener serves.
async fn counted() -> (Api, SocketAddr) {
    let metrics = Arc::new(Metrics::default());
    let api = Api::start_with(ApiOptions {
        metrics: Arc::clone(&metrics),
        ..fast()
    })
    .await;
    (api, ops(&metrics).await)
}

/// US1.1, SC-001: one link and two clients read 1 and 2; a client leaves and it reads 1.
#[tokio::test(flavor = "multi_thread")]
async fn links_and_clients_are_counted_while_connected() {
    let home = tempfile::tempdir().unwrap();
    let (api, ops) = counted().await;
    let before = scrape(ops).await;
    assert_eq!((value(&before, LINKS), value(&before, CLIENTS)), (0, 0));

    let _daemon = api.daemon("d1", catalog(home.path(), vec![])).await;
    let mut first = api.client().await;
    let mut second = api.client().await;
    // Each socket has its hello once it is authenticated, so both are counted by now.
    let _ = first
        .ask(json!({"id":1,"type":"list_daemon_details"}))
        .await;
    let _ = second
        .ask(json!({"id":1,"type":"list_daemon_details"}))
        .await;
    let both = scrape(ops).await;
    assert_eq!(
        (value(&both, LINKS), value(&both, CLIENTS)),
        (1, 2),
        "{both}"
    );

    drop(second);
    until_reads(ops, CLIENTS, 1).await;
    assert_eq!(value(&scrape(ops).await, LINKS), 1);
}

/// US1.2: traffic both ways moves every byte series above 0, and a later scrape is never lower.
#[tokio::test(flavor = "multi_thread")]
async fn byte_counters_grow_with_traffic_and_never_go_back() {
    let home = tempfile::tempdir().unwrap();
    let (api, ops) = counted().await;
    let _daemon = api.daemon("d1", catalog(home.path(), vec![])).await;
    let mut ws = api.client().await;
    // Routed to the daemon and answered by it: link out and in, client in and out.
    let _ = ws
        .ask(json!({"id":1,"type":"end_session","daemon":"d1","session":"s"}))
        .await;
    let first = scrape(ops).await;
    for series in BYTES {
        assert!(value(&first, series) > 0, "{series} in:\n{first}");
    }
    let _ = ws
        .ask(json!({"id":2,"type":"end_session","daemon":"d1","session":"s"}))
        .await;
    let second = scrape(ops).await;
    for series in BYTES {
        assert!(
            value(&second, series) >= value(&first, series),
            "{series}: {first}\nthen\n{second}"
        );
    }
}

/// US1.3, FR-009: every 429 of the sign-in limiter is one `sign_in_rate` refusal.
#[tokio::test(flavor = "multi_thread")]
async fn each_sign_in_429_is_one_sign_in_rate_refusal() {
    let metrics = Arc::new(Metrics::default());
    let rig = rig_with(3, Arc::clone(&metrics)).await;
    let ops = ops(&metrics).await;
    let noisy = rig.browser("10.0.8.1");
    let limited = off(move || {
        (0..6)
            .filter(|_| {
                noisy
                    .start("github", None)
                    .is_err_and(|refused| refused.status == 429)
            })
            .count()
    })
    .await;
    assert_eq!(limited, 3, "a limit of 3 refuses the last 3 of 6");
    let text = scrape(ops).await;
    assert_eq!(
        value(
            &text,
            r#"micold_orchestrator_refusals_total{reason="sign_in_rate"}"#
        ),
        3,
        "{text}"
    );
}

/// US1.4, FR-001 and "ops listener not configured": the client API port answers `/metrics` as any
/// unknown path; only the ops port serves it, and only to `GET`.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_get_on_the_ops_port_is_served() {
    let (api, ops) = counted().await;
    let unknown = request(api.addr, "GET /no-such-path HTTP/1.1", UPGRADE).await;
    let metrics = request(api.addr, "GET /metrics HTTP/1.1", UPGRADE).await;
    assert_eq!(unknown.0, 404, "{}", unknown.1);
    assert_eq!(metrics.0, unknown.0, "{}", metrics.1);
    assert!(!metrics.2.contains("micold_orchestrator_"), "{}", metrics.2);

    let (status, head, _) = request(ops, "POST /metrics HTTP/1.1", CLOSE).await;
    assert_eq!(status, 405, "{head}");
    assert!(scrape(ops).await.contains(LINKS));
}

/// "Ops listener not configured": with no ops address nothing serves `/metrics`; the client API
/// port answers it as any unknown path.
#[tokio::test(flavor = "multi_thread")]
async fn without_an_ops_address_no_port_serves_metrics() {
    let api = Api::start_with(fast()).await;
    let (status, head, body) = request(api.addr, "GET /metrics HTTP/1.1", UPGRADE).await;
    assert_eq!(status, 404, "{head}");
    assert!(!body.contains("micold_orchestrator_"), "{body}");
}
