//! US3 across real daemons: `[mcp] hide_from_other_daemons` (T021, #1727 FR-007, FR-008).

use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_daemon::config_watch::ConfigRuntime;
use serde_json::json;

use crate::support::{record_when, within, Orchestrator};
use crate::{Peer, PROJECT};

/// No `[daemon] id`: the catalogue keeps the id the rig's daemons share, so the project identity
/// they serve stays one.
fn config_text(hidden: bool) -> String {
    format!(
        "schema = 1\n[daemon]\nname = \"d\"\nkind = \"host\"\n\
         [mcp]\nhide_from_other_daemons = {hidden}\n"
    )
}

/// Start daemon `id` with `[mcp] hide_from_other_daemons = hidden`; the runtime lets a test edit it.
async fn start(
    orchestrator: &Orchestrator,
    id: &str,
    n: u128,
    hidden: bool,
) -> (Peer, Arc<ConfigRuntime>) {
    let mut kept = None;
    let peer = Peer::start_with(orchestrator, id, PROJECT, n, |state, dir| {
        let path = dir.join("daemon.toml");
        std::fs::write(&path, config_text(hidden)).unwrap();
        let runtime = Arc::new(ConfigRuntime::open(&path).expect("a valid file"));
        state.set_config(Arc::clone(&runtime));
        kept = Some(runtime);
    })
    .await;
    (peer, kept.expect("prepared"))
}

fn refs(answer: &serde_json::Value) -> Vec<String> {
    let rows = answer["sessions"].as_array().cloned().unwrap_or_default();
    rows.iter()
        .map(|r| r["ref"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// s1, s2: rows omitted; a read is the `not_found` of a missing session.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_daemons_sessions_are_unlisted_and_unreadable() {
    let orchestrator = Orchestrator::start().await;
    let a = Peer::start(&orchestrator, "alpha", PROJECT, 1).await;
    let (b, _runtime) = start(&orchestrator, "beta", 2, true).await;
    let listed = a.call("list_sessions", json!({})).await;
    let text = listed.to_string();
    assert!(
        !text.contains("beta") && listed["unreachable"] == json!([]),
        "{text}"
    );
    assert_eq!(refs(&listed).len(), 1, "{text}");
    let hidden = a
        .call_err(
            "get_session",
            json!({ "session": format!("beta:{}", b.session.0) }),
        )
        .await;
    let missing = a
        .call_err(
            "get_session",
            json!({ "session": format!("nowhere:{}", b.session.0) }),
        )
        .await;
    assert!(hidden.to_string().contains("not_found"), "{hidden}");
    let same = |v: &serde_json::Value| v.to_string().replace("beta", "X").replace("nowhere", "X");
    assert_eq!(same(&hidden), same(&missing));
}

/// s3: the hidden daemon's own agents see their sessions and the others'.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_daemons_own_agents_still_see_its_sessions() {
    let orchestrator = Orchestrator::start().await;
    let a = Peer::start(&orchestrator, "alpha", PROJECT, 1).await;
    let (b, _runtime) = start(&orchestrator, "beta", 2, true).await;
    let found = refs(&b.call("list_sessions", json!({})).await);
    assert!(found.iter().any(|r| r.starts_with("beta:")), "{found:?}");
    assert!(found.iter().any(|r| r.starts_with("alpha:")), "{found:?}");
    let _ = a;
}

/// s4: offline, a hidden daemon is not named.
#[tokio::test(flavor = "multi_thread")]
async fn an_offline_hidden_daemon_is_not_named() {
    let orchestrator = Orchestrator::start().await;
    let a = Peer::start(&orchestrator, "alpha", PROJECT, 1).await;
    let (b, _runtime) = start(&orchestrator, "beta", 2, true).await;
    b.daemon.drop_link();
    orchestrator
        .clock
        .advance(micold_core::protocol::keepalive::LIVENESS_DEADLINE);
    record_when(&orchestrator, "beta", |r| r["health"] == "offline").await;
    let listed = a.call("list_sessions", json!({})).await;
    let text = listed.to_string();
    assert!(
        !text.contains("beta") && listed["unreachable"] == json!([]),
        "{text}"
    );
    let denied = a
        .call_err(
            "get_session",
            json!({ "session": format!("beta:{}", b.session.0) }),
        )
        .await;
    assert!(denied.to_string().contains("not_found"), "{denied}");
    assert!(!denied.to_string().contains("offline"), "{denied}");
}

/// A changed `[mcp]` value ends the link and redials, so the announcement is current.
#[tokio::test(flavor = "multi_thread")]
async fn a_config_change_redials_with_the_current_announcement() {
    let orchestrator = Orchestrator::start().await;
    let a = Peer::start(&orchestrator, "alpha", PROJECT, 1).await;
    let (b, runtime) = start(&orchestrator, "beta", 2, false).await;
    assert_eq!(refs(&a.call("list_sessions", json!({})).await).len(), 2);
    for (hidden, rows) in [(true, 1), (false, 2)] {
        std::fs::write(runtime.path(), config_text(hidden)).unwrap();
        runtime.check(Instant::now() + Duration::from_secs(120));
        within("the announcement follows the setting", async {
            while refs(&a.call("list_sessions", json!({})).await).len() != rows {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await;
    }
    let _ = b;
}

/// The target's own backstop: a hidden daemon answers `PeerHidden` before it reads the call, and
/// serves the same call once the setting is off.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_target_answers_peer_hidden_before_reading_the_call() {
    use micold_core::mcp::peer::{PeerOp, PeerTarget, ReadOp};
    use micold_core::protocol::messages::DaemonMsg;
    let orchestrator = Orchestrator::start().await;
    let (b, runtime) = start(&orchestrator, "beta", 2, true).await;
    let identity = b.state().catalog_snapshot().projects[0].identity.clone();
    let caller = micold_core::protocol::routing::WireDaemonId::new("alpha").unwrap();
    let call = PeerOp::Read {
        target: PeerTarget {
            daemon: caller.clone(),
            local_ref: b.session.0.to_string(),
        },
        op: ReadOp::GetSession,
    };
    let ask = |call: PeerOp| {
        micold_daemon::mcp::peer_serve::answer(
            b.state().clone(),
            7,
            caller.clone(),
            identity.clone(),
            call,
        )
    };
    assert!(matches!(
        ask(call.clone()).await,
        DaemonMsg::PeerHidden { req: 7 }
    ));
    std::fs::write(runtime.path(), config_text(false)).unwrap();
    runtime.check(Instant::now() + Duration::from_secs(120));
    assert!(matches!(
        ask(call).await,
        DaemonMsg::PeerServed { req: 7, .. }
    ));
}
