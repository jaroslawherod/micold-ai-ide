//! #1742 M3 (T029, US2.7, FR-005, SC-005): each daemon link is held within 10% of
//! `link_bytes_per_second` in each direction, slowed and never refused; another daemon's link and
//! a client's route are unaffected.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use micold_core::platform::limits::Limit;
use micold_core::platform::metrics::{Channel, Direction, Metrics};
use micold_core::platform::protocol::version::SCHEMA_HASH;
use micold_orchestrator::platform::config::LimitSettings;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::json;

use crate::history::catalog;
use crate::support::{announcement, FakeDaemon};
use crate::ws_session_control::project_and_root;
use crate::ws_support::{fast, Api};

/// The cap of the link under test: small, so a few seconds show it.
const RATE: u32 = 40_000;
/// How long the traffic is measured.
const WINDOW: Duration = Duration::from_secs(5);

async fn capped() -> (Api, Arc<Metrics>) {
    let metrics = Arc::new(Metrics::default());
    let api = Api::start_with(ApiOptions {
        limits: LimitSettings {
            link_bytes_per_second: Limit::On(NonZeroU32::new(RATE).unwrap()),
            ..LimitSettings::default()
        },
        metrics: Arc::clone(&metrics),
        ..fast()
    })
    .await;
    (api, metrics)
}

/// Assert `bytes` is within 10% of what `RATE` allows over `window` (SC-005).
fn assert_held_to_the_cap(bytes: u64, window: Duration, what: &str) {
    let allowed = f64::from(RATE) * window.as_secs_f64();
    let share = bytes as f64 / allowed;
    assert!(
        (0.9..=1.1).contains(&share),
        "{what}: {bytes} bytes in {window:?} is {share:.3} of the cap's {allowed}"
    );
}

/// Inbound, SC-005: a daemon sending as fast as it can is read at the cap, and a second linked
/// daemon is answered meanwhile.
#[tokio::test]
async fn a_daemon_sending_above_the_cap_is_read_at_the_cap_and_another_daemon_is_unaffected() {
    let dir = tempfile::tempdir().unwrap();
    let (api, metrics) = capped().await;
    let _other = api.daemon("d2", catalog(dir.path(), vec![])).await;
    let mut noisy = FakeDaemon::link(&api.orchestrator, &announcement("noisy")).await;
    let flood = tokio::spawn(async move {
        let big = "x".repeat(1_000);
        loop {
            noisy.hello_with(SCHEMA_HASH, &big).await;
        }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    let before = metrics.bytes(Channel::Link, Direction::In);
    let mut ws = api.client().await;
    let started = tokio::time::Instant::now();
    let answered = ws
        .ask(json!({"id": 1, "type": "list_providers", "daemon": "d2"}))
        .await;
    assert!(
        started.elapsed() < Duration::from_secs(2) && answered["type"] != "error",
        "the other daemon is served while the first floods: {answered}"
    );
    tokio::time::sleep(WINDOW.saturating_sub(started.elapsed())).await;
    let carried = metrics.bytes(Channel::Link, Direction::In) - before;
    flood.abort();
    // The other daemon's own heartbeat traffic is a few hundred bytes: well inside the 10%.
    assert_held_to_the_cap(carried, WINDOW, "daemon to orchestrator");
}

/// A `terminal` session on `d1` opened over `ws` whose shell reads (and discards) its input; with
/// `output` it also prints as fast as it can in the background, so both directions carry load.
async fn flooding_terminal(ws: &mut crate::ws_support::Ws, output: bool) -> String {
    let (project, root) = project_and_root(ws).await;
    let created = ws
        .ask(json!({"id":1,"type":"create_session","daemon":"d1","project":project,"location":root,"kind":"terminal"}))
        .await;
    let session = created["session"].as_str().expect("a session").to_owned();
    let opened = ws
        .ask(json!({"id":2,"type":"open_terminal","daemon":"d1","session":session}))
        .await;
    assert_eq!(opened["type"], "terminal_opened", "{opened}");
    let command = if output {
        "stty -echo; (while :; do head -c 900 /dev/zero | tr '\\0' z; echo; done) & cat >/dev/null\n"
    } else {
        "stty -echo; cat >/dev/null\n"
    };
    ws.send(terminal_input(&session, 1, command)).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    session
}

fn terminal_input(session: &str, serial: u64, text: &str) -> serde_json::Value {
    json!({"id": 100 + serial, "type": "terminal_input", "session": session, "serial": serial,
           "data": base64::engine::general_purpose::STANDARD.encode(text)})
}

/// What the input-flooding client saw over the window.
struct Flood {
    outputs: usize,
}

/// Send 999-byte input lines for `WINDOW`, reading whatever arrives: output is counted, and a
/// refusal or an end fails (never `busy`, never `slow-consumer`, the route stays open).
async fn flood_input(ws: &mut crate::ws_support::Ws, session: &str) -> Flood {
    let line = format!("{}\n", "y".repeat(999));
    let started = tokio::time::Instant::now();
    let (mut serial, mut outputs) = (1_u64, 0);
    while started.elapsed() < WINDOW {
        serial += 1;
        ws.send(terminal_input(session, serial, &line)).await;
        while let Ok(message) = tokio::time::timeout(Duration::from_millis(1), ws.next()).await {
            assert!(
                message["type"] != "error" && message["type"] != "terminal_ended",
                "input is slowed, never refused or ended: {message}"
            );
            outputs += usize::from(message["type"] == "terminal_output");
        }
    }
    Flood { outputs }
}

/// Outbound, SC-005, R4, US2.7: terminal input sent above the cap is slowed to it, never answered
/// `busy`, the route stays open, and the daemon's terminal output keeps arriving meanwhile on the
/// other direction, which is held to its own cap.
#[tokio::test]
async fn terminal_input_above_the_cap_is_slowed_to_it_and_never_busy() {
    let dir = tempfile::tempdir().unwrap();
    let (api, metrics) = capped().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let session = flooding_terminal(&mut ws, true).await;
    let (out_before, in_before) = (
        metrics.bytes(Channel::Link, Direction::Out),
        metrics.bytes(Channel::Link, Direction::In),
    );
    let started = tokio::time::Instant::now();
    let flood = flood_input(&mut ws, &session).await;
    // The window as it really ran: a loaded runner stretches the flood past `WINDOW`, and the cap
    // is a rate, so what the link carried is judged over the time it took.
    let window = started.elapsed();
    let out = metrics.bytes(Channel::Link, Direction::Out) - out_before;
    let inbound = metrics.bytes(Channel::Link, Direction::In) - in_before;
    assert_held_to_the_cap(
        out,
        window,
        "orchestrator to daemon, while output floods the other way",
    );
    let allowed = f64::from(RATE) * window.as_secs_f64();
    assert!(
        inbound as f64 <= allowed * 1.1,
        "daemon to orchestrator keeps its own cap: {inbound} bytes of {allowed}"
    );
    assert!(
        flood.outputs >= 5,
        "terminal output keeps arriving while input is capped: {} frames",
        flood.outputs
    );
}

/// US2.7: an ordinary client request toward a daemon whose outbound link is saturated is slowed
/// but answered, the client's socket stays open and nothing is `busy` or `slow-consumer`.
#[tokio::test]
async fn a_request_toward_a_daemon_with_a_saturated_link_is_answered_and_the_route_stays_open() {
    let dir = tempfile::tempdir().unwrap();
    let (api, _metrics) = capped().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut flooder = api.client().await;
    let session = flooding_terminal(&mut flooder, false).await;
    let mut ws = api.client().await;
    let requests = async {
        for id in 1..=10_u64 {
            let reply = ws
                .ask(json!({"id": id, "type": "list_providers", "daemon": "d1"}))
                .await;
            assert!(
                reply["type"] != "error" && reply["type"] != "busy",
                "a request is slowed, never refused: {reply}"
            );
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        // The route is still open: one more request is served.
        let reply = ws
            .ask(json!({"id": 99, "type": "list_providers", "daemon": "d1"}))
            .await;
        assert!(reply["type"] != "error", "{reply}");
    };
    let _ = tokio::join!(requests, flood_input(&mut flooder, &session));
}
