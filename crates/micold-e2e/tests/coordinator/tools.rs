//! #2778 M2 (T022, US5, US7, FR-010 to FR-014): a coordinator's session calls the micold tool server
//! as its MCP client would. `create_worktree` works in a project of its selection, on either of two
//! daemons that hold a clone, and is refused `project_not_assigned` for any other; the selection is
//! read at each call (US5 s3, US7 s1); another coordinator's unit is not found; no result names a
//! daemon. The retry, `no_capacity` and three-repository cases are in
//! `crates/micold-daemon/tests/orchestrator/start_flow.rs`, where the daemons can be made to fail.

use std::collections::BTreeSet;
use std::time::Duration;

use micold_e2e::cluster::{Cluster, PortForward};
use micold_e2e::env::cluster_or_skip;
use micold_e2e::mcp_tools::{binding_files, Tools};
use serde_json::{json, Value};

use crate::support::{claude_sessions_lock, cloned_project, ok, tools_of, Api, DAEMONS, IDENTITY};

const REPOSITORY: &str = "https://github.com/octo/repo";
/// A second project both daemons can clone (`deploy/e2e/fake-github.yaml`), added to a selection
/// after the first (US7 s1).
const SECOND_REPOSITORY: &str = "https://github.com/octo/second";
const SECOND_IDENTITY: &str = "remote:github.com/octo/second";

/// A coordinator made through the client API, removed when the test ends, passed or not.
pub(crate) struct Made<'a> {
    api: &'a Api,
    pub(crate) id: String,
}

impl Drop for Made<'_> {
    fn drop(&mut self) {
        let reply = self
            .api
            .connect()
            .ask(json!({"type":"remove_coordinator","coordinator":self.id}));
        if !std::thread::panicking() {
            ok(reply.expect("remove_coordinator"), "remove_coordinator");
        }
    }
}

/// A coordinator with its session running on the first daemon, and the tool server as that
/// session's MCP client reaches it.
pub(crate) struct Running<'a> {
    pub(crate) tools: Tools,
    _forward: PortForward,
    pub(crate) made: Made<'a>,
}

impl<'a> Running<'a> {
    pub(crate) fn start(cluster: &Cluster, api: &'a Api, name: &str, projects: &[&str]) -> Self {
        let before: BTreeSet<String> = binding_files(cluster).into_iter().collect();
        let mut ws = api.connect();
        let created = ok(
            ws.ask(json!({"type":"create_coordinator","name":name,"projects":projects}))
                .expect("create_coordinator"),
            "create_coordinator",
        );
        assert_eq!(created["type"], "coordinator", "{created}");
        let id = created["coordinator"]["id"]
            .as_str()
            .expect("an id")
            .to_owned();
        let made = Made { api, id };
        let started = ok(
            ws.ask(
                json!({"type":"start_coordinator_session","coordinator":made.id,
                "daemon":DAEMONS[0]}),
            )
            .expect("start_coordinator_session"),
            "start_coordinator_session",
        );
        assert_eq!(started["type"], "coordinator_runtime", "{started}");
        let file = api.until(
            "the coordinator's MCP binding file",
            Duration::from_secs(60),
            || {
                binding_files(cluster)
                    .into_iter()
                    .find(|f| !before.contains(f))
            },
        );
        let (tools, forward) = tools_of(cluster, api, &file);
        Self {
            tools,
            _forward: forward,
            made,
        }
    }

    /// Ends the coordinator's session, as the user stopping it would; its tool server goes with it.
    pub(crate) fn end_session(&self) {
        let mut ws = self.made.api.connect();
        let runtime = ok(
            ws.ask(json!({"type":"get_coordinator_runtime","coordinator":self.made.id}))
                .expect("get_coordinator_runtime"),
            "get_coordinator_runtime",
        );
        let session = runtime["runtime"]["session"]
            .as_str()
            .unwrap_or_else(|| panic!("a running session: {runtime}"))
            .to_owned();
        ok(
            ws.ask(json!({"type":"end_session","daemon":DAEMONS[0],"session":session}))
                .expect("end_session"),
            "end_session",
        );
    }

    /// Starts the coordinator's session again and takes the tool server of the new one. The
    /// runtime may already have started it (`occupied`): the new binding file is what is waited for.
    pub(crate) fn start_again(&mut self, cluster: &Cluster, before: &BTreeSet<String>) {
        let api = self.made.api;
        let _ = api.connect().ask(
            json!({"type":"start_coordinator_session","coordinator":self.made.id,
            "daemon":DAEMONS[0]}),
        );
        let file = api.until(
            "the coordinator's new MCP binding file",
            Duration::from_secs(60),
            || {
                binding_files(cluster)
                    .into_iter()
                    .find(|f| !before.contains(f))
            },
        );
        let (tools, forward) = tools_of(cluster, api, &file);
        self.tools = tools;
        self._forward = forward;
    }

    /// Replaces the selection by the user's request, as the client's coordinator page does.
    fn select(&self, projects: &[&str]) {
        let set = ok(
            self.made
                .api
                .connect()
                .ask(
                    json!({"type":"set_coordinator_projects","coordinator":self.made.id,
                    "projects":projects}),
                )
                .expect("set_coordinator_projects"),
            "set_coordinator_projects",
        );
        assert_eq!(set["type"], "coordinator", "{set}");
    }
}

/// End the workers `units` of `coordinator` (their sessions and worktrees), so the next case's
/// placement does not see this one's load (`tools` asserts the spread over the daemons). Removing
/// a coordinator marks its units done but leaves their sessions running.
pub(crate) fn end_workers(coordinator: &Running<'_>, units: &[String]) {
    for unit in units {
        let ended = coordinator
            .tools
            .result("delete_worktree", json!({"ref": unit}));
        assert_eq!(
            ended["isError"],
            json!(false),
            "delete_worktree {unit}: {ended}"
        );
    }
}

/// The project both daemons hold a clone of, so a worker can be placed on either.
pub(crate) fn clone_on_both(api: &Api) {
    let mut ws = api.connect();
    for daemon in DAEMONS {
        cloned_project(api, &mut ws, daemon, REPOSITORY);
        cloned_project(api, &mut ws, daemon, SECOND_REPOSITORY);
    }
}

/// The error of a refused call: its code and message.
pub(crate) fn refusal(result: &Value) -> (String, String) {
    assert_eq!(result["isError"], json!(true), "{result}");
    let error = &result["structuredContent"]["error"];
    (
        error["code"].as_str().unwrap_or_default().to_owned(),
        error["message"].as_str().unwrap_or_default().to_owned(),
    )
}

/// The daemon the worktree on `branch` was made on, from the client API's view (the tool results
/// name none): the project id of its location starts with its daemon's id.
fn daemon_of_worker(api: &Api, branch: &str) -> &'static str {
    placed_on(api, branch).unwrap_or_else(|| panic!("no location on {branch}"))
}

/// The daemon the worktree on `branch` was made on, once the client API lists its location.
pub(crate) fn placed_on(api: &Api, branch: &str) -> Option<&'static str> {
    let reply = api
        .connect()
        .ask(json!({"type":"subscribe"}))
        .expect("subscribe");
    let project = reply["snapshot"]["locations"]
        .as_array()
        .and_then(|rows| rows.iter().find(|l| l["branch"] == json!(branch)))
        .and_then(|l| l["project_id"].as_str())?
        .to_owned();
    let daemon = DAEMONS.into_iter().find(|d| project.starts_with(d));
    Some(daemon.unwrap_or_else(|| panic!("{project} is on no known daemon")))
}

pub(crate) fn assert_no_daemon_names(what: &str, result: &Value) {
    let text = result.to_string();
    for daemon in DAEMONS {
        assert!(!text.contains(daemon), "{what} names {daemon}: {text}");
    }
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
    clone_on_both(&api);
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
    clone_on_both(&api);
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
    for tool in ["get_session", "read_session_output"] {
        let theirs = second.tools.result(tool, json!({"ref":unit}));
        assert_eq!(refusal(&theirs).0, "not_found", "{tool}: {theirs}");
        assert_no_daemon_names(tool, &theirs);
    }
    let listed = second.tools.call("list_sessions", json!({}));
    assert!(!listed.to_string().contains(&branch), "{listed}");
}
