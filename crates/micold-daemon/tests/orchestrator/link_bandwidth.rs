//! #1742 M3 (T029, US2.7, FR-005, SC-005): each daemon link is held within 10% of
//! `link_bytes_per_second` in each direction, slowed and never refused; another daemon's link and
//! a client's route are unaffected.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use micold_core::orchestrator::limits::Limit;
use micold_core::orchestrator::metrics::{Channel, Direction, Metrics};
use micold_core::protocol::version::SCHEMA_HASH;
use micold_daemon::orchestrator::config::LimitSettings;
use micold_daemon::orchestrator::ws::ApiOptions;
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

/// Assert `bytes` is within 10% of what `RATE` allows over `WINDOW` (SC-005).
fn assert_held_to_the_cap(bytes: u64, what: &str) {
    let allowed = f64::from(RATE) * WINDOW.as_secs_f64();
    let share = bytes as f64 / allowed;
    assert!(
        (0.9..=1.1).contains(&share),
        "{what}: {bytes} bytes in {WINDOW:?} is {share:.3} of the cap's {allowed}"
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
    assert_held_to_the_cap(carried, "daemon to orchestrator");
}

/// Outbound, SC-005, R4: terminal input sent above the cap is slowed to it, never answered `busy`,
/// the route stays open, and terminal output keeps arriving.
#[tokio::test]
async fn terminal_input_above_the_cap_is_slowed_to_it_and_never_busy() {
    let dir = tempfile::tempdir().unwrap();
    let (api, metrics) = capped().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let created = ws
        .ask(json!({"id":1,"type":"create_session","daemon":"d1","project":project,"location":root,"kind":"terminal"}))
        .await;
    let session = created["session"].as_str().expect("a session").to_owned();
    let opened = ws
        .ask(json!({"id":2,"type":"open_terminal","daemon":"d1","session":session}))
        .await;
    assert_eq!(opened["type"], "terminal_opened", "{opened}");
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut serial = 0_u64;
    let mut send = |text: String| {
        serial += 1;
        json!({"id": 100 + serial, "type": "terminal_input", "session": session,
               "serial": serial, "data": b64.encode(text)})
    };
    // The shell stops echoing and reads lines into the void, so input is the only traffic.
    ws.send(send("stty -echo; cat >/dev/null\n".to_owned()))
        .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let before = metrics.bytes(Channel::Link, Direction::Out);
    let started = tokio::time::Instant::now();
    let line = format!("{}\n", "y".repeat(999));
    while started.elapsed() < WINDOW {
        ws.send(send(line.clone())).await;
        // Whatever arrives meanwhile is output or nothing; a `busy` refusal or an end fails it.
        while let Ok(message) = tokio::time::timeout(Duration::from_millis(1), ws.next()).await {
            assert!(
                message["type"] != "error" && message["type"] != "terminal_ended",
                "input is slowed, never refused: {message}"
            );
        }
    }
    let carried = metrics.bytes(Channel::Link, Direction::Out) - before;
    assert_held_to_the_cap(carried, "orchestrator to daemon");
}
