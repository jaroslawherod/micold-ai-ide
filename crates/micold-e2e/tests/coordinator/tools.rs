//! #2778 M2 (T022, US5, US7, FR-010 to FR-014): a coordinator's session calls the micold tool server
//! as its MCP client would. `create_worktree` works in a project of its selection, on either of two
//! daemons that hold a clone, and is refused `project_not_assigned` for any other; the selection is
//! read at each call (US5 s3, US7 s1); another coordinator's unit is not found; no result names a
//! daemon. The retry, `no_capacity` and three-repository cases are in
//! `crates/micold-orchestrator/tests/orchestrator/start_flow.rs`, where the daemons can be made to fail.

use std::collections::BTreeSet;
use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::json;

use crate::rig::{
    assert_no_daemon_names, placed_on, ready_on_both, refusal, Running, SECOND_IDENTITY,
};
use crate::support::{claude_sessions_lock, Api, DAEMONS, IDENTITY};

/// The daemon the worktree on `branch` was made on, from the client API's view (the tool results
/// name none): the project id of its location starts with its daemon's id.
fn daemon_of_worker(api: &Api, branch: &str) -> &'static str {
    placed_on(api, branch).unwrap_or_else(|| panic!("no location on {branch}"))
}

#[test]
fn a_coordinator_works_in_its_selection_and_the_next_call_follows_a_change() {
    let Some(cluster) = cluster_or_skip("coordinator::tools") else {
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
    let branch = |n: &str| format!("coord-{n}-{stamp}");
    let coordinator = Running::start(&cluster, &api, &format!("tools-{stamp}"), &[IDENTITY]);
    let tools = &coordinator.tools;

    // US5 s1: a worker in a selected project; the project is named as the client shows it.
    let made = tools.result(
        "create_worktree",
        json!({"project":"repo","branch":branch("a")}),
    );
    assert_eq!(made["isError"], json!(false), "{made}");
    assert_eq!(
        made["structuredContent"]["ref"],
        json!(format!("repo / {}", branch("a"))),
        "{made}"
    );
    assert_no_daemon_names("create_worktree", &made);

    // US5 s2: a project outside the selection is refused, naming it and what to do.
    let other = tools.result(
        "create_worktree",
        json!({"project":"elsewhere","branch":branch("x")}),
    );
    let (code, message) = refusal(&other);
    assert_eq!(code, "project_not_assigned", "{other}");
    assert!(
        message.contains("is not in your selection; ask the user to add it"),
        "{message}"
    );

    // US5 s3: the selection is read at each call. The worker already running stays; a new one in the
    // deselected project is refused.
    coordinator.select(&[]);
    let refused = tools.result(
        "create_worktree",
        json!({"project":"repo","branch":branch("b")}),
    );
    assert_eq!(refusal(&refused).0, "project_not_assigned", "{refused}");
    let listed = tools.call("list_sessions", json!({}));
    assert!(
        listed["sessions"].to_string().contains(&branch("a")),
        "the running worker is still listed: {listed}"
    );
    assert_no_daemon_names("list_sessions", &listed);

    // US7 s1: the project added back is accepted by the next call, and so is a new project
    // added to the selection (refused until it is).
    coordinator.select(&[IDENTITY]);
    let again = tools.result(
        "create_worktree",
        json!({"project":"repo","branch":branch("c")}),
    );
    assert_eq!(again["isError"], json!(false), "{again}");
    assert_no_daemon_names("create_worktree", &again);
    let not_yet = tools.result(
        "create_worktree",
        json!({"project":"second","branch":branch("d")}),
    );
    assert_eq!(refusal(&not_yet).0, "project_not_assigned", "{not_yet}");
    coordinator.select(&[IDENTITY, SECOND_IDENTITY]);
    let added = tools.result(
        "create_worktree",
        json!({"project":"second","branch":branch("d")}),
    );
    assert_eq!(added["isError"], json!(false), "{added}");
    assert_eq!(
        added["structuredContent"]["ref"],
        json!(format!("second / {}", branch("d"))),
        "{added}"
    );
    assert_no_daemon_names("create_worktree", &added);

    // FR-012, SC-006: both daemons hold the clones and the placement spreads the workers over
    // them by load, so the three workers do not all land on one.
    let placed: BTreeSet<&str> = ["a", "c", "d"]
        .into_iter()
        .map(|n| daemon_of_worker(&api, &branch(n)))
        .collect();
    assert_eq!(placed.len(), DAEMONS.len(), "workers landed on {placed:?}");

    // The neighbourhood lists the selection and names no daemon.
    let near = tools.call("neighbourhood", json!({}));
    assert_eq!(near["role"], "coordinator", "{near}");
    assert_no_daemon_names("neighbourhood", &near);
}

#[test]
fn another_coordinators_unit_is_not_found() {
    let Some(cluster) = cluster_or_skip("coordinator::tools") else {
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
    let first = Running::start(&cluster, &api, &format!("owner-{stamp}"), &[IDENTITY]);
    let second = Running::start(&cluster, &api, &format!("other-{stamp}"), &[IDENTITY]);

    let branch = format!("coord-own-{stamp}");
    let made = first
        .tools
        .call("create_worktree", json!({"project":"repo","branch":branch}));
    let unit = made["ref"].as_str().expect("a ref").to_owned();

    // The owner reaches its unit; the other coordinator, with the same project selected, does not.
    let own = first.tools.result("get_session", json!({"ref":unit}));
    assert_eq!(own["isError"], json!(false), "{own}");
    // #2815: the schema's `session` argument takes the unit ref and the session id.
    let session_id = first.tools.call("get_session", json!({"ref":unit}))["session"]
        .as_str()
        .expect("a session id")
        .to_owned();
    for target in [unit.as_str(), session_id.as_str()] {
        let read = first
            .tools
            .result("read_session_output", json!({"session":target}));
        assert_eq!(read["isError"], json!(false), "{target}: {read}");
    }
    for tool in ["get_session", "read_session_output"] {
        let theirs = second.tools.result(tool, json!({"ref":unit}));
        assert_eq!(refusal(&theirs).0, "not_found", "{tool}: {theirs}");
        assert_no_daemon_names(tool, &theirs);
    }
    let listed = second.tools.call("list_sessions", json!({}));
    assert!(!listed.to_string().contains(&branch), "{listed}");
}
