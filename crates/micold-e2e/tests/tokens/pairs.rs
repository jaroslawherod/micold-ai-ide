//! Daemons of another release against this orchestrator (#2126 M7, T060, FR-015, FR-025, SC-012).
//! `OLDER` is a real provisioned daemon that announces only `sessions`
//! (`MICOLD_LINK_CAPABILITIES`), so the orchestrator meets a daemon without work orders or task
//! tokens and must drive it the old way. The link stubs below announce other releases' versions.
//! The test daemon announces a protocol version and capability set of its own (`register
//! --protocol-version --capabilities`), so the orchestrator meets an older daemon the way it would
//! on a lagging host. The reverse pair (a new daemon, an older orchestrator) cannot be built here:
//! there is no older orchestrator image and no knob for one, so `ws_*` and `version_mismatch.rs`
//! cover it in process (drift-M7.md).

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::support::{cloned_project, ready, Api, DAEMONS};
use micold_e2e::fleet::daemons::OLDER;

const PUBLIC_URL: &str = "https://github.com/olden/repo";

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
    ready(&cluster);
    let api = Api::open(&cluster);
    api.wait_online(DAEMONS[0], Duration::from_secs(120));

    // The real daemon reports its held tokens; the current release's capabilities include them.
    let current = held(&api, DAEMONS[0]);
    assert_eq!(current["type"], "held_tokens", "{current}");

    // A real daemon of an older release (announces `sessions` only): a session starts on it the
    // old way, with no token handed over and no error, and the client's view of its held tokens
    // is the refusal "unsupported" (needs a newer daemon, FR-025, SC-012).
    api.wait_online(*OLDER, Duration::from_secs(120));
    let older = row(&api, *OLDER);
    // `cert-renew` is added for every enrolled daemon, whatever the knob says.
    assert_eq!(
        older["capabilities"],
        json!(["cert-renew", "sessions"]),
        "{older}"
    );
    let mut ws = api.connect();
    let project = cloned_project(&api, &mut ws, *OLDER, PUBLIC_URL);
    let created = api.check(
        ws.ask(json!({"type":"create_session","daemon":*OLDER,"project":project,"location":format!("{project}#"),"kind":"terminal"}))
            .expect("create_session"),
        "create_session on the older daemon",
    );
    assert_eq!(created["type"], "session_created", "{created}");
    let refusal = held(&api, *OLDER);
    assert_eq!(refusal["type"], "error", "{refusal}");
    assert_eq!(refusal["code"], "refused", "{refusal}");
    assert_eq!(refusal["reason"], "unsupported", "{refusal}");
    assert!(
        api.git_tokens("olden/repo").is_empty(),
        "the older daemon was handed a token: {:?}",
        api.git_tokens("olden/repo")
    );
    let session = created["session"].as_str().expect("a session id");
    api.check(
        ws.ask(json!({"type":"end_session","daemon":*OLDER,"session":session}))
            .expect("end_session"),
        "end_session on the older daemon",
    );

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
    assert_eq!(reply["code"], "refused", "{reply}");
    assert_eq!(reply["reason"], "unsupported", "{reply}");
    assert_eq!(held(&api, DAEMONS[0])["type"], "held_tokens");

    // Within the range with work orders only: exactly that capability is listed.
    let _work = cluster
        .hold_announcing("old-work", 97, &["work-order/1"])
        .expect("an older daemon with work orders is accepted");
    let work = row(&api, "old-work");
    assert_eq!(work["status"], "online", "{work}");
    assert_eq!(work["capabilities"], json!(["work-order/1"]), "{work}");

    // Below the range: listed as needing an update, never online, and no session is routed to it.
    let _too_old = cluster.hold_announcing("too-old", 96, &[]);
    let too_old = row(&api, "too-old");
    assert_eq!(too_old["status"], "needs_update", "{too_old}");
    let id = too_old["id"].as_str().expect("an id");
    let refused = held(&api, id);
    assert_eq!(
        refused["type"], "error",
        "the daemon is not reachable: {refused}"
    );
}
