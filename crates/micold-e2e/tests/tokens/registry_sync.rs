//! #2277 M1 T011 (US1, FR-001, FR-002, FR-004, FR-025, SC-001, SC-003) on kind: the orchestrator's
//! project registry follows the sidebar on the real stack. A project cloned by URL is listed with
//! its placement; forgotten, the placement goes; added again by its path, it is back; each change
//! is seen within the 5 s Settings polls at. Then the daemon is restarted (a stateless one comes
//! back with an empty catalog): its placement survives, and a project forgotten before the restart
//! stays forgotten. The restart case lives here rather than in the `restart` suite: only this suite
//! installs the orchestrator's store and a daemon sidecar to restart.

use std::time::Duration;

use micold_e2e::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::support::{cloned_project, ready, Api, DAEMONS};

const URL: &str = "https://github.com/olden/repo";
const IDENTITY: &str = "remote:github.com/olden/repo";
/// SC-001: Settings shows a change within 5 seconds.
const POLL_BOUND: Duration = Duration::from_secs(5);

/// The paths `IDENTITY` is placed at on `daemon`.
fn placed_on(api: &Api, daemon: &str) -> Vec<String> {
    let reply = api
        .connect()
        .ask(json!({"type":"list_project_registry"}))
        .expect("list_project_registry");
    reply["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["identity"] == IDENTITY)
        .flat_map(|p| p["placements"].as_array().cloned().unwrap_or_default())
        .filter(|pl| pl["daemon"] == daemon)
        .filter_map(|pl: Value| pl["path"].as_str().map(str::to_owned))
        .collect()
}

/// Stops daemon-0's process and waits until the orchestrator has seen it go and come back: until
/// the drop is seen, `list_daemons` still says `online` and a request is refused `offline`.
fn restart(api: &Api, daemon: &str) {
    let _ = api.cluster.exec(
        &api.cluster
            .orchestrator_pod()
            .expect("the orchestrator pod"),
        "daemon-0",
        &["sh", "-c", "kill -TERM 1"],
    );
    api.until(
        &format!("daemon {daemon} to drop"),
        Duration::from_secs(60),
        || {
            let reply = api.connect().ask(json!({"type":"list_daemons"})).ok()?;
            let online = reply["rows"]
                .as_array()?
                .iter()
                .any(|d| d["id"] == daemon && d["status"] == "online");
            (!online).then_some(())
        },
    );
    api.wait_online(daemon, Duration::from_secs(180));
}

#[test]
fn the_registry_follows_add_and_forget_and_survives_a_daemon_restart() {
    let Some(cluster) = cluster_or_skip("tokens::registry_sync") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));

    // Cloned by URL: listed with its placement.
    let project = cloned_project(&api, &mut ws, daemon, URL);
    let path = api.until("the clone to be placed", POLL_BOUND, || {
        placed_on(&api, daemon).into_iter().next()
    });

    // Forgotten: the placement goes.
    api.check(
        ws.ask(json!({"type":"forget_project","daemon":daemon,"project":project}))
            .expect("forget_project"),
        "forget_project",
    );
    api.until("the forget to reach the registry", POLL_BOUND, || {
        placed_on(&api, daemon).is_empty().then_some(())
    });

    // Added by its path: placed again.
    api.check(
        ws.ask(json!({"type":"add_project","daemon":daemon,"path":path}))
            .expect("add_project"),
        "add_project",
    );
    api.until("the add by path to reach the registry", POLL_BOUND, || {
        placed_on(&api, daemon).contains(&path).then_some(())
    });

    // The daemon restarts: the placement survives (a stateless daemon is given it back).
    restart(&api, daemon);
    std::thread::sleep(POLL_BOUND);
    assert!(
        placed_on(&api, daemon).contains(&path),
        "the placement survives the restart\n{}",
        api.diagnostics()
    );

    // Forgotten, then restarted again: it stays forgotten.
    let again = cloned_project(&api, &mut ws, daemon, URL);
    api.check(
        ws.ask(json!({"type":"forget_project","daemon":daemon,"project":again}))
            .expect("forget_project"),
        "forget_project",
    );
    restart(&api, daemon);
    std::thread::sleep(POLL_BOUND);
    assert!(
        placed_on(&api, daemon).is_empty(),
        "a forgotten project stays forgotten\n{}",
        api.diagnostics()
    );
}
