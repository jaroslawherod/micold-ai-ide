//! The stateless daemon on kind (#2126 M9, T073, US7, FR-023): a daemon killed while it holds a
//! task keeps no record of it, the orchestrator lists the task as interrupted, and Restart hands
//! the restarted daemon a fresh token. The daemon's data directory holds no `projects.json` once
//! migration step 2 is confirmed. The other path (an order cut before the daemon answers is sent
//! again) is `ws_stateless_restart` in the daemon's integration tests: a restart in the middle of
//! an order cannot be timed on a cluster without a slow fake.

use std::time::Duration;

use micold_e2e::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::support::{cloned_project, ready, Api, DAEMONS};

const OWN: &str = "fake-good-initech-0123456789";
const URL: &str = "https://github.com/initech/core";
const DATA: &str = "/var/lib/micold-daemons/daemon-0/daemon";

fn exists(api: &Api, name: &str) -> bool {
    api.exec_daemon(
        0,
        &["sh", "-c", &format!("test -e {DATA}/{name} && echo yes")],
    )
    .trim()
        == "yes"
}

/// Removes the tokens declared for `owner` that an earlier test left: two of them would make the
/// project's token ambiguous (`github_token_ambiguous`).
fn forget_tokens_of(api: &Api, ws: &mut micold_e2e::ws::Ws, owner: &str) {
    let list = ws
        .ask(json!({"type":"list_github_tokens"}))
        .expect("list_github_tokens");
    for token in list["tokens"].as_array().expect("tokens") {
        if token["owner"] == owner {
            api.check(
                ws.ask(json!({"type":"remove_github_token","token":token["id"],"confirm":true}))
                    .expect("remove_github_token"),
                "remove_github_token",
            );
        }
    }
}

fn interrupted(api: &Api) -> Vec<Value> {
    let reply = api
        .connect()
        .ask(json!({"type":"list_interrupted_tasks"}))
        .expect("list_interrupted_tasks");
    assert_eq!(reply["type"], "interrupted_tasks", "{reply}");
    reply["tasks"].as_array().expect("tasks").clone()
}

fn held(api: &Api, daemon: &str) -> Vec<Value> {
    let reply = api
        .connect()
        .ask(json!({"type":"get_held_tokens","daemon":daemon}))
        .expect("get_held_tokens");
    assert_eq!(reply["type"], "held_tokens", "{reply}");
    reply["tokens"].as_array().expect("tokens").clone()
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
    assert_eq!(held(&api, daemon).len(), 1, "the location's task is held");
    assert!(interrupted(&api).is_empty());

    // The daemon keeps nothing on disk between runs (FR-023, T070).
    api.until(
        "the daemon to drop its project file",
        Duration::from_secs(180),
        || (!exists(&api, "projects.json")).then_some(()),
    );

    // Killed: the container restarts and dials again as a new process.
    let _ = api.cluster.exec(
        &api.cluster
            .orchestrator_pod()
            .expect("the orchestrator pod"),
        "daemon-0",
        &["sh", "-c", "kill -TERM 1"],
    );
    let listed = api.until(
        "the restart to interrupt the task",
        Duration::from_secs(180),
        || Some(interrupted(&api)).filter(|rows| !rows.is_empty()),
    );
    assert_eq!(listed.len(), 1, "{listed:?}\n{}", api.diagnostics());
    assert_eq!(listed[0]["daemon"], daemon);
    assert_eq!(listed[0]["project"], json!(project));
    api.wait_online(daemon, Duration::from_secs(120));
    assert!(
        held(&api, daemon).is_empty(),
        "the restarted daemon holds nothing"
    );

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
    assert_eq!(held(&api, daemon).len(), 1, "the task holds a fresh token");
    assert!(interrupted(&api).is_empty());
}

/// #2299: a project cloned after the daemon went stateless is listed again once daemon-0 restarts
/// (a daemon-only restart; the whole-stack restart of #2299 is the in-process `both_restart` test): the orchestrator's registry places it,
/// and lists it to the restarted daemon, which keeps no catalog.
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

    let _ = api.cluster.exec(
        &api.cluster
            .orchestrator_pod()
            .expect("the orchestrator pod"),
        "daemon-0",
        &["sh", "-c", "kill -TERM 1"],
    );
    api.wait_online(daemon, Duration::from_secs(120));
    // The orchestrator's cached view may list the row before the daemon does: ask the daemon.
    api.until(
        "the restarted daemon to list the project again",
        Duration::from_secs(180),
        || {
            let reply = api
                .connect()
                .ask(json!({"type":"list_branches","daemon":daemon,"project":project}))
                .ok()?;
            (reply["type"] != "error").then_some(())
        },
    );
}
