//! #2061 M6a2 (contracts/setup-ws.md): over `/api/ws` a signed-in client sets a project's setup
//! command, runs and stops it at a location and follows the latest run's state and output; a
//! client that opens later sees the ended run, relayed from the daemon's own `SetupOutputWatch`.
// unix-only: the fixtures run `git` and a shell on temporary repositories.
#![cfg(unix)]

use micold_core::platform::protocol::keepalive::LIVENESS_DEADLINE;
use serde_json::{json, Value};

use crate::history::{catalog, catalog_failing_save};
use crate::mcp::init_repo;
use crate::ws_session_control::project_and_root;
use crate::ws_support::{fast, Api, Ws};

/// Unsolicited messages until one satisfies `want`, with every `setup_output` line read on the way.
async fn until(ws: &mut Ws, lines: &mut Vec<String>, want: impl Fn(&Value) -> bool) -> Value {
    loop {
        let message = ws.next().await;
        if message["type"] == "setup_output" {
            lines.extend(
                message["lines"]
                    .as_array()
                    .expect("lines")
                    .iter()
                    .map(|l| l.as_str().expect("a line").to_owned()),
            );
        }
        if want(&message) {
            return message;
        }
    }
}

fn at(id: u64, kind: &str, project: &str, location: &str) -> Value {
    json!({"id":id,"type":kind,"daemon":"d1","project":project,"location":location})
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_command_is_set_run_followed_and_read_by_a_later_client() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    let none = ws
        .ask(json!({"id":1,"type":"get_project_setup","daemon":"d1","project":project}))
        .await;
    assert_eq!(none["type"], "project_setup", "{none}");
    assert_eq!(none["command"], Value::Null, "{none}");
    let unset = ws.ask(at(2, "run_setup", &project, &root)).await;
    assert_eq!(unset["reason"], "invalid_input", "no command yet: {unset}");

    let set = ws
        .ask(
            json!({"id":3,"type":"set_project_setup","daemon":"d1","project":project,
        "command":"  echo hello; echo world  "}),
        )
        .await;
    assert_eq!(set["command"], "echo hello; echo world", "trimmed: {set}");
    let read = ws
        .ask(json!({"id":4,"type":"get_project_setup","daemon":"d1","project":project}))
        .await;
    assert_eq!(read["command"], "echo hello; echo world", "{read}");

    let opened = ws.ask(at(5, "open_setup", &project, &root)).await;
    assert_eq!(opened["type"], "setup_opened", "{opened}");
    assert_eq!(opened["run"], Value::Null, "no run yet: {opened}");

    let started = ws.ask(at(6, "run_setup", &project, &root)).await;
    assert_eq!(started["type"], "ok", "{started}");
    let mut lines = Vec::new();
    let ended = until(&mut ws, &mut lines, |m| {
        m["type"] == "setup_changed" && m["run"]["state"] == "succeeded"
    })
    .await;
    assert_eq!(ended["location"], root.as_str(), "{ended}");
    assert_eq!(ended["run"]["reason"], "Exited with status 0.", "{ended}");
    // The last batch may follow the end.
    while !lines.contains(&"Exited with status 0.".to_owned()) {
        let mut seen = Vec::new();
        until(&mut ws, &mut seen, |m| m["type"] == "setup_output").await;
        lines.extend(seen);
    }
    assert_eq!(lines[..2], ["hello", "world"], "{lines:?}");

    let nothing = ws.ask(at(7, "stop_setup", &project, &root)).await;
    assert_eq!(nothing["reason"], "not_found", "nothing runs: {nothing}");

    let mut later = api.client().await;
    let seen = later.ask(at(8, "open_setup", &project, &root)).await;
    assert_eq!(seen["run"]["state"], "succeeded", "{seen}");
    assert_eq!(
        seen["lines"],
        json!(["hello", "world", "Exited with status 0."]),
        "{seen}"
    );
    assert_eq!(seen["first_line"], 0, "{seen}");

    ws.send(json!({"id":9,"type":"close_setup","location":root}))
        .await;
    let again = ws
        .ask(json!({"id":10,"type":"close_setup","location":root}))
        .await;
    assert_eq!(again["code"], "not_found", "closed once: {again}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_setup_is_stopped_and_a_second_run_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    ws.ask(
        json!({"id":1,"type":"set_project_setup","daemon":"d1","project":project,
        "command":"echo started; sleep 30"}),
    )
    .await;
    ws.ask(at(2, "open_setup", &project, &root)).await;
    assert_eq!(
        ws.ask(at(3, "run_setup", &project, &root)).await["type"],
        "ok"
    );
    let mut lines = Vec::new();
    until(&mut ws, &mut lines, |m| {
        m["type"] == "setup_changed" && m["run"]["state"] == "running"
    })
    .await;

    let busy = ws.ask(at(4, "run_setup", &project, &root)).await;
    assert_eq!(busy["reason"], "busy", "{busy}");
    assert_eq!(
        ws.ask(at(5, "stop_setup", &project, &root)).await["type"],
        "ok"
    );
    let stopped = until(&mut ws, &mut lines, |m| {
        m["type"] == "setup_changed" && m["run"]["state"] == "stopped"
    })
    .await;
    assert_eq!(stopped["run"]["reason"], "Stopped.", "{stopped}");

    let foreign = ws
        .ask(json!({"id":6,"type":"run_setup","daemon":"d9","project":project,"location":root}))
        .await;
    assert_eq!(foreign["reason"], "not_permitted", "{foreign}");
    let elsewhere = ws.ask(at(7, "open_setup", &project, "other#x")).await;
    assert_eq!(elsewhere["code"], "not_found", "{elsewhere}");
}

/// A command the daemon already holds (set elsewhere, or kept across an orchestrator restart) is
/// never wiped by a web run or a new worktree: the orchestrator holds nothing and sends nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_the_daemon_holds_survives_a_web_run_and_a_new_worktree() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start().await;
    let held = dir.path().to_path_buf();
    let _daemon = api
        .daemon_with("d1", catalog(dir.path(), vec![]), |state| {
            let command = micold_core::workspaces::setup::SetupCommand::parse("echo kept")
                .expect("a command");
            state.set_setup_command(&held, Some(command));
        })
        .await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    ws.ask(at(1, "open_setup", &project, &root)).await;
    let started = ws.ask(at(2, "run_setup", &project, &root)).await;
    assert_eq!(
        started["type"], "ok",
        "the daemon's command runs: {started}"
    );
    let mut lines = Vec::new();
    let ended = until(&mut ws, &mut lines, |m| {
        m["type"] == "setup_changed" && m["run"]["state"] == "succeeded"
    })
    .await;
    assert_eq!(ended["run"]["command"], "echo kept", "{ended}");

    let created = ws
        .ask(
            json!({"id":3,"type":"create_worktree","daemon":"d1","project":project,
            "branch":"alpha","from":"new"}),
        )
        .await;
    let location = created["location"].as_str().expect("a location").to_owned();
    let opened = ws.ask(at(4, "open_setup", &project, &location)).await;
    let run = if opened["run"].is_null() {
        until(&mut ws, &mut lines, |m| {
            m["type"] == "setup_changed" && m["run"]["state"] == "succeeded"
        })
        .await["run"]
            .clone()
    } else {
        opened["run"].clone()
    };
    assert_eq!(run["command"], "echo kept", "the worktree ran setup: {run}");
}

/// The relay ends with the daemon: the client is told once, so it opens the run again.
#[tokio::test(flavor = "multi_thread")]
async fn a_followed_setup_is_reset_when_its_daemon_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let opened = ws.ask(at(1, "open_setup", &project, &root)).await;
    assert_eq!(opened["type"], "setup_opened", "{opened}");

    daemon.drop_link();
    // Since #1730 a lost link parks the relay's conn; it ends when the daemon (here crashed, its
    // conns gone) links again without it, once the orchestrator has seen the old link go: a
    // second client's read is `daemon_unreachable` from then on.
    let mut probe = api.client().await;
    let gone = async {
        for id in 100.. {
            let read = probe
                .ask(json!({"id":id,"type":"get_settings","daemon":"d1"}))
                .await;
            if read["code"] == "daemon_unreachable" {
                return;
            }
            tokio::task::yield_now().await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(15), gone)
        .await
        .expect("the orchestrator saw the link go");
    let _relinked = crate::linked_daemon::Daemon::link_state(
        &api.orchestrator,
        "d1",
        std::sync::Arc::clone(&daemon.state),
    );
    let mut lines = Vec::new();
    let reset = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        until(&mut ws, &mut lines, |m| m["type"] == "setup_reset"),
    )
    .await
    .expect("a reset once the daemon was lost");
    assert_eq!(reset["location"], root.as_str(), "{reset}");
}

/// #2061 M6a2b T219: the orchestrator keeps the command in its store, so `get_project_setup`
/// answers after the orchestrator restarted and the daemon restarted (holding no command), and a
/// run sends the kept command to the daemon first.
#[tokio::test(flavor = "multi_thread")]
async fn a_saved_command_survives_an_orchestrator_and_a_daemon_restart() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let set = ws
        .ask(
            json!({"id":1,"type":"set_project_setup","daemon":"d1","project":project,
            "command":"echo kept"}),
        )
        .await;
    assert_eq!(set["command"], "echo kept", "{set}");
    drop(ws);
    drop(daemon);

    let data = api.stop().await;
    let api = Api::start_tokens_in(data, fast(), |_, _| {}).await;
    // A fresh daemon state: the daemon restarted and holds no command.
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (again, root_again) = project_and_root(&mut ws).await;
    assert_eq!((&again, &root_again), (&project, &root), "the same project");
    let read = ws
        .ask(json!({"id":2,"type":"get_project_setup","daemon":"d1","project":project}))
        .await;
    assert_eq!(read["command"], "echo kept", "kept across restarts: {read}");

    ws.ask(at(3, "open_setup", &project, &root)).await;
    let started = ws.ask(at(4, "run_setup", &project, &root)).await;
    assert_eq!(
        started["type"], "ok",
        "the kept command is sent first: {started}"
    );
    let mut lines = Vec::new();
    let ended = until(&mut ws, &mut lines, |m| {
        m["type"] == "setup_changed" && m["run"]["state"] == "succeeded"
    })
    .await;
    assert_eq!(ended["run"]["command"], "echo kept", "{ended}");

    let cleared = ws
        .ask(json!({"id":5,"type":"set_project_setup","daemon":"d1","project":project}))
        .await;
    assert_eq!(cleared["command"], Value::Null, "{cleared}");
    drop(ws);
    let data = api.stop().await;
    let api = Api::start_tokens_in(data, fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let read = ws
        .ask(json!({"id":6,"type":"get_project_setup","daemon":"d1","project":project}))
        .await;
    assert_eq!(
        read["command"],
        Value::Null,
        "a cleared command stays cleared: {read}"
    );
}

/// Forgetting a project forgets its kept setup command (#2061 M6a2b review A): adding it again
/// later never runs a command nobody saved for it.
#[tokio::test(flavor = "multi_thread")]
async fn forgetting_a_project_forgets_its_setup_command() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let set = ws
        .ask(
            json!({"id":1,"type":"set_project_setup","daemon":"d1","project":project,
            "command":"echo kept"}),
        )
        .await;
    assert_eq!(set["command"], "echo kept", "{set}");
    let forgotten = ws
        .ask(json!({"id":2,"type":"forget_project","daemon":"d1","project":project}))
        .await;
    assert_eq!(forgotten["type"], "ok", "{forgotten}");
    let read = ws
        .ask(json!({"id":3,"type":"get_project_setup","daemon":"d1","project":project}))
        .await;
    assert_eq!(
        read["command"],
        Value::Null,
        "forgotten with its project: {read}"
    );
}

/// Forgetting an offline daemon forgets the setup commands kept for its projects (#2061 M6a2b
/// review A): the daemon enrolled again under its id starts with none.
#[tokio::test(flavor = "multi_thread")]
async fn forgetting_a_daemon_forgets_its_setup_commands() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let set = ws
        .ask(
            json!({"id":1,"type":"set_project_setup","daemon":"d1","project":project,
            "command":"echo kept"}),
        )
        .await;
    assert_eq!(set["command"], "echo kept", "{set}");
    daemon.drop_link();
    // The clock moves past the liveness deadline until the orchestrator, having seen the link
    // go, lists the daemon offline.
    let offline = async {
        loop {
            api.orchestrator
                .clock
                .advance(LIVENESS_DEADLINE + std::time::Duration::from_secs(1));
            let daemons = api.orchestrator.daemons().await;
            if daemons
                .iter()
                .any(|d| d["id"] == "d1" && d["health"] == "offline")
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(15), offline)
        .await
        .expect("d1 listed offline");
    let forgotten = ws
        .ask(json!({"id":2,"type":"forget_daemon","daemon":"d1"}))
        .await;
    assert_eq!(forgotten["type"], "ok", "{forgotten}");

    let _again = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let read = ws
        .ask(json!({"id":3,"type":"get_project_setup","daemon":"d1","project":project}))
        .await;
    assert_eq!(
        read["command"],
        Value::Null,
        "forgotten with its daemon: {read}"
    );
}

/// A daemon that fails to remove a project (its catalog cannot save) never answers the user's
/// forget with an ack, and the command the user forgot is not put back (#2061 D18): adding the
/// project again never runs one nobody saved for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_forget_the_daemon_fails_does_not_put_the_setup_command_back() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api
        .daemon_with("d1", catalog_failing_save(dir.path()), |_| {})
        .await;
    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let set = ws
        .ask(
            json!({"id":1,"type":"set_project_setup","daemon":"d1","project":project,
            "command":"echo kept"}),
        )
        .await;
    assert_eq!(set["command"], "echo kept", "{set}");
    let forgotten = ws
        .ask(json!({"id":2,"type":"forget_project","daemon":"d1","project":project}))
        .await;
    assert_ne!(forgotten["type"], "ok", "the daemon failed: {forgotten}");
    let read = ws
        .ask(json!({"id":3,"type":"get_project_setup","daemon":"d1","project":project}))
        .await;
    assert_eq!(
        read["command"],
        Value::Null,
        "not put back after a lost or failed removal: {read}"
    );
}
