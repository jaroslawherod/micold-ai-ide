//! The stateless daemon on kind (#2126 M9, T073, US7, FR-023): a daemon killed while it holds a
//! task keeps no record of it, the orchestrator lists the task as interrupted and holds its
//! location's token for the restarted daemon again (#2614), and Restart hands it a fresh token. The daemon's data directory holds no `projects.json` once
//! migration step 2 is confirmed. The other path (an order cut before the daemon answers is sent
//! again) is `ws_stateless_restart` in the daemon's integration tests: a restart in the middle of
//! an order cannot be timed on a cluster without a slow fake.

use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::support::{cloned_project, forget_tokens_of, ready, restart_daemon, Api, DAEMONS};

/// #2626 restarts the first daemon, so it runs here with the other restart cases (the tokens shard's
/// `stateless::` filter): among the other tests its restart, on top of theirs, put the container
/// in kubelet's crash backoff while their sockets were open.
#[path = "mcp_resume.rs"]
mod child_worktree;

const OWN: &str = "fake-good-initech-0123456789";
const URL: &str = "https://github.com/initech/core";
use crate::resume::DATA;

fn exists(api: &Api, name: &str) -> bool {
    api.exec_daemon(
        0,
        &["sh", "-c", &format!("test -e {}/{name} && echo yes", *DATA)],
    )
    .trim()
        == "yes"
}

/// The interrupted tasks of `project`. The orchestrator and the daemon are the suite's: what an
/// earlier test left there is listed too.
fn interrupted(api: &Api, project: &str) -> Vec<Value> {
    let reply = api
        .connect()
        .ask(json!({"type":"list_interrupted_tasks"}))
        .expect("list_interrupted_tasks");
    assert_eq!(reply["type"], "interrupted_tasks", "{reply}");
    let mut tasks = reply["tasks"].as_array().expect("tasks").clone();
    tasks.retain(|t| t["project"] == project);
    tasks
}

/// The tokens `daemon` holds for the own checkout of `project`. An earlier test's projects stay
/// placed on the daemon, and after a restart their checkouts hold a token too until the daemon
/// finds no session there.
fn held(api: &Api, daemon: &str, project: &str) -> Vec<Value> {
    let reply = api
        .connect()
        .ask(json!({"type":"get_held_tokens","daemon":daemon}))
        .expect("get_held_tokens");
    assert_eq!(reply["type"], "held_tokens", "{reply}");
    let mut tokens = reply["tokens"].as_array().expect("tokens").clone();
    let task = format!("location:{project}#");
    tokens.retain(|t| t["task"] == task.as_str());
    tokens
}

/// Whether the daemon itself answers for `project`: a stateless daemon that restarted does not
/// until the orchestrator has given it the project again.
fn knows(api: &Api, daemon: &str, project: &str) -> bool {
    api.connect()
        .ask(json!({"type":"list_branches","daemon":daemon,"project":project}))
        .is_ok_and(|reply| reply["type"] != "error")
}

#[test]
fn a_daemon_killed_with_a_running_task_lists_it_and_restart_hands_a_fresh_token() {
    let Some(cluster) = cluster_or_skip("tokens::stateless") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));
    forget_tokens_of(&api, &mut ws, "initech");
    api.check(
        ws.ask(json!({"type":"add_github_token","name":"initech","value":OWN,"owner":"initech"}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let project = cloned_project(&api, &mut ws, daemon, URL);
    let created = api.check(
        ws.ask(
            json!({"type":"create_session","daemon":daemon,"project":project,
            "location":format!("{project}#"),"kind":"terminal"}),
        )
        .expect("create_session"),
        "create_session",
    );
    assert_eq!(created["type"], "session_created", "{created}");
    assert_eq!(
        held(&api, daemon, &project).len(),
        1,
        "the location's task is held"
    );
    assert!(interrupted(&api, &project).is_empty());

    // The daemon keeps nothing on disk between runs (FR-023, T070).
    api.until(
        "the daemon to drop its project file",
        Duration::from_secs(180),
        || (!exists(&api, "projects.json")).then_some(()),
    );

    // Killed: the container restarts and dials again as a new process.
    micold_e2e::fleet::daemons::terminate(&api.cluster, daemon);
    let listed = api.until(
        "the restart to interrupt the task",
        Duration::from_secs(180),
        || Some(interrupted(&api, &project)).filter(|rows| !rows.is_empty()),
    );
    assert_eq!(listed.len(), 1, "{listed:?}\n{}", api.diagnostics());
    assert_eq!(listed[0]["daemon"], daemon);
    api.wait_online(daemon, Duration::from_secs(120));
    // The orchestrator hands the restarted daemon the token of the location the task was at
    // before it resumes anything there (#2614), so the task stays listed interrupted while its
    // location is held again: a session the daemon resumes there has its token. The daemon answers
    // for the project only after that.
    api.until(
        "the restarted daemon to know the project again",
        Duration::from_secs(180),
        || knows(&api, daemon, &project).then_some(()),
    );
    let reheld = held(&api, daemon, &project);
    assert_eq!(reheld.len(), 1, "the location is held again: {reheld:?}");

    let task = listed[0]["task"].as_str().expect("a task id");
    // A fresh connection: the first sat idle through the restart, and the orchestrator closes a
    // client idle for `ws::IDLE` (40 s), which a restart in kubelet's back-off outlasts.
    let mut ws = api.connect();
    let restarted = api.check(
        ws.ask(json!({"type":"restart_task","daemon":daemon,"task":task}))
            .expect("restart_task"),
        "restart_task",
    );
    assert_eq!(restarted["type"], "ok", "{restarted}");
    assert_eq!(
        held(&api, daemon, &project).len(),
        1,
        "the task holds a fresh token"
    );
    assert!(interrupted(&api, &project).is_empty());
}

/// #2299: a project cloned after the daemon went stateless is listed again once the first daemon restarts
/// and the orchestrator container restarts (what `local-stack-down` then `local-stack` does): the
/// orchestrator's registry places it, and lists it to the restarted daemon, which keeps no catalog.
#[test]
fn a_project_cloned_after_migration_is_listed_again_when_the_daemon_restarts() {
    let Some(cluster) = cluster_or_skip("tokens::stateless") else {
        return;
    };
    ready(&cluster);
    let api = Api::open(&cluster);
    let mut ws = api.connect();
    let daemon = DAEMONS[0];
    api.wait_online(daemon, Duration::from_secs(120));
    forget_tokens_of(&api, &mut ws, "initech");
    api.check(
        ws.ask(json!({"type":"add_github_token","name":"initech","value":OWN,"owner":"initech"}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let project = cloned_project(&api, &mut ws, daemon, URL);
    api.until(
        "the daemon to drop its project file",
        Duration::from_secs(180),
        || (!exists(&api, "projects.json")).then_some(()),
    );

    // #2299 is the whole stack: the daemon restarts (until the new process answers), then the
    // orchestrator container, which forgets the daemon's earlier boot.
    restart_daemon(&api, daemon);
    cluster
        .restart_orchestrator()
        .expect("restart the orchestrator container");
    ready(&cluster);
    let api = Api::open(&cluster);
    api.wait_online(daemon, Duration::from_secs(180));
    // The orchestrator's cached view may list the row before the daemon does: ask the daemon.
    api.until(
        "the restarted daemon to list the project again",
        Duration::from_secs(180),
        || knows(&api, daemon, &project).then_some(()),
    );
}
