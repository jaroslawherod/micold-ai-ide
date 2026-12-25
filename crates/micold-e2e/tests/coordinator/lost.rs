//! #2823: a coordinator's worker whose daemon is killed with its session. The session never ran a
//! turn, so it has no conversation and nothing resumes it when the daemon is back: within a minute
//! the worker is shown stopped, its open work is no longer listed as running, and the coordinator's
//! `start_session` says it ended and `read_session_output` never says there is no such worker. A
//! worker whose daemon is gone for good is step W1 of `scripts/e2e/e2e-kind-coordinator.sh`.

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::rig::{assert_no_daemon_names, end_workers, placed_on, ready_on_both, refusal, Running};
use crate::support::{claude_sessions_lock, restart_daemon, Api, DAEMONS, IDENTITY};

/// The row of the child with `session` as the coordinator page lists it.
fn child(api: &Api, coordinator: &str, session: &str) -> Option<Value> {
    let reply = api
        .connect()
        .ask(json!({"type":"list_children","coordinator":coordinator}))
        .ok()?;
    let rows = reply["children"].as_array()?;
    rows.iter().find(|r| r["session"] == session).cloned()
}

#[test]
fn a_worker_killed_with_its_daemon_ends_stopped_and_its_tools_say_so() {
    let Some(cluster) = cluster_or_skip("coordinator::lost") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    ready_on_both(&api);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let coordinator = Running::start(&cluster, &api, &format!("lost-{stamp}"), &[IDENTITY]);
    let tools = &coordinator.tools;

    // A worker away from the coordinator's own daemon (the first one), which must stay up.
    let mut beside = Vec::new();
    let mut found = None;
    for n in 0..4 {
        let branch = format!("lost-{n}-{stamp}");
        let made = tools.call("create_worktree", json!({"project":"repo","branch":branch}));
        let unit = made["ref"].as_str().expect("a ref").to_owned();
        let daemon = api.until(
            "the worker's location in the client API",
            Duration::from_secs(30),
            || placed_on(&api, &branch),
        );
        if daemon != DAEMONS[0] {
            found = Some((unit, daemon));
            break;
        }
        beside.push(unit);
    }
    let (unit, daemon) = found.expect("a worker on the second daemon in four starts");
    end_workers(&coordinator, &beside);
    let session = tools.call("get_session", json!({"session":unit}))["session"]
        .as_str()
        .expect("a session id")
        .to_owned();
    let started = tools.call("start_session", json!({"session":session}));
    assert_eq!(started["lifecycle"], "running", "{started}");
    let before = child(&api, &coordinator.made.id, &session).expect("the worker's row");
    assert_eq!(before["state"], "working", "{before}");

    restart_daemon(&api, daemon);

    api.until(
        "the killed worker to be shown stopped",
        Duration::from_secs(60),
        || {
            let row = child(&api, &coordinator.made.id, &session)?;
            (row["state"] == "stopped").then_some(())
        },
    );
    let listed = tools.call("list_sessions", json!({}));
    assert!(!listed.to_string().contains(&session), "{listed}");
    for target in [unit.as_str(), session.as_str()] {
        // A restarted daemon still holds the worker's session record, so its output stays
        // readable (empty here: no turn ever ran); only a session that is gone is `unit_ended`.
        let read = tools.result("read_session_output", json!({"session":target}));
        if read["isError"] == json!(true) {
            assert_eq!(
                refusal(&read).0,
                "unit_ended",
                "read_session_output: {read}"
            );
        }
        assert_no_daemon_names("read_session_output", &read);
        // A worker that ended is never started again.
        let start = tools.result("start_session", json!({"session":target}));
        assert_eq!(refusal(&start).0, "unit_ended", "start_session: {start}");
        assert_no_daemon_names("start_session", &start);
    }
}
