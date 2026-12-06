//! Daemons of another release against this orchestrator (#2126 M7, T060, FR-015, FR-025, SC-012).
//! The test daemon announces a protocol version and capability set of its own (`register
//! --protocol-version --capabilities`), so the orchestrator meets an older daemon the way it would
//! on a lagging host. The reverse pair (a new daemon, an older orchestrator) cannot be built here:
//! there is no older orchestrator image and no knob for one, so `ws_*` and `version_mismatch.rs`
//! cover it in process (drift-M7.md).

use std::time::Duration;

use micold_e2e::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::support::{Api, DAEMONS};

/// The row `list_daemon_details` has for the daemon named `name`, once it is listed.
fn row(api: &Api, name: &str) -> Value {
    api.until(
        &format!("{name} to be listed"),
        Duration::from_secs(60),
        || {
            let reply = api
                .connect()
                .ask(json!({"type":"list_daemon_details"}))
                .ok()?;
            reply["rows"]
                .as_array()?
                .iter()
                .find(|d| d["name"] == name || d["id"] == name)
                .cloned()
        },
    )
}

fn held(api: &Api, daemon: &str) -> Value {
    api.connect()
        .ask(json!({"type":"get_held_tokens","daemon":daemon}))
        .expect("get_held_tokens")
}

#[test]
fn an_older_daemon_works_the_old_way_and_one_too_old_is_not_online() {
    let Some(cluster) = cluster_or_skip("tokens::pairs") else {
        return;
    };
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    let api = Api::open(&cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(120));

    // The real daemon reports its held tokens; the current release's capabilities include them.
    let current = held(&api, DAEMONS[0]);
    assert_eq!(current["type"], "held_tokens", "{current}");

    // Within the range, no capability: online, listed with what it announced, and the per-task
    // hand-over is refused for it, not an error of the link (FR-025).
    let _old = cluster
        .hold_announcing("old-97", 97, &[])
        .expect("an older daemon within the range is accepted");
    let old = row(&api, "old-97");
    assert_eq!(old["status"], "online", "{old}\n{}", api.diagnostics());
    assert_eq!(old["protocol_version"], 97, "{old}");
    assert_eq!(old["capabilities"], json!([]), "{old}");
    let id = old["id"].as_str().expect("an id").to_owned();
    let reply = held(&api, &id);
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(reply["code"], "unsupported", "{reply}");
    assert_eq!(held(&api, DAEMONS[0])["type"], "held_tokens");

    // Within the range with work orders only: exactly that capability is listed.
    let _work = cluster
        .hold_announcing("old-work", 97, &["work-order/1"])
        .expect("an older daemon with work orders is accepted");
    let work = row(&api, "old-work");
    assert_eq!(work["status"], "online", "{work}");
    assert_eq!(work["capabilities"], json!(["work-order/1"]), "{work}");

    // Below the range: listed as needing an update, never online, and no session is routed to it.
    let _ = cluster.hold_announcing("too-old", 96, &[]);
    let too_old = row(&api, "too-old");
    assert_eq!(too_old["status"], "needs_update", "{too_old}");
    let id = too_old["id"].as_str().expect("an id");
    let refused = held(&api, id);
    assert_eq!(
        refused["type"], "error",
        "the daemon is not reachable: {refused}"
    );
}
