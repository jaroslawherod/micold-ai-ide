//! What the `coordinator` suite and the `access` suite (#2816) share: a coordinator with its session,
//! the workers it starts, and the reading of a refusal.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::time::Duration;

use micold_e2e::fleet::cluster::{Cluster, PortForward};
use micold_e2e::platform::mcp_tools::{binding_files, binding_files_in, Tools};
use serde_json::{json, Value};

use crate::support::{
    cloned_project, forget_tokens_of, map_project, ok, token_id, tools_in, tools_of, try_tools_in,
    Api, DAEMONS, IDENTITY,
};

const REPOSITORY: &str = "https://github.com/octo/repo";
/// The fake GitHub repository behind `IDENTITY`.
pub(crate) const REPO: &str = "octo/repo";
/// A second project both daemons can clone (`deploy/e2e/fake-github/`), added to a selection
/// after the first (US7 s1).
const SECOND_REPOSITORY: &str = "https://github.com/octo/second";
pub(crate) const SECOND_IDENTITY: &str = "remote:github.com/octo/second";

/// A coordinator made through the client API, removed when the test ends, passed or not.
pub(crate) struct Made<'a> {
    api: &'a Api,
    pub(crate) id: String,
}

impl Drop for Made<'_> {
    fn drop(&mut self) {
        let remove = json!({"type":"remove_coordinator","coordinator":self.id});
        if std::thread::panicking() {
            // A second panic here would abort the suite, and hide every other test's result.
            if let Some(mut ws) = self.api.try_connect() {
                let _ = ws.ask(remove);
            }
            return;
        }
        let reply = self.api.connect().ask(remove);
        ok(reply.expect("remove_coordinator"), "remove_coordinator");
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

    /// `self` with the tool server of its session as its daemon resumed it.
    #[allow(dead_code)] // the access suite's; the coordinator suite shares this file
    pub(crate) fn with_tools(mut self, tools: Tools, forward: PortForward) -> Self {
        self.tools = tools;
        self._forward = forward;
        self
    }

    /// Replaces the selection by the user's request, as the client's coordinator page does.
    pub(crate) fn select(&self, projects: &[&str]) {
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
///
/// The coordinator's daemon is waited for first: after a restart of the orchestrator it links again
/// in its own time, and without a link it cannot end a worker (#3243).
pub(crate) fn end_workers(coordinator: &Running<'_>, units: &[String]) {
    coordinator.made.api.until(
        "the coordinator's daemon is linked",
        Duration::from_secs(90),
        || {
            let listed = coordinator.tools.result("list_queue", json!({}));
            (listed["isError"] == json!(false)).then_some(())
        },
    );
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
///
/// The orchestrator pod can be Ready before its daemons have registered, and a request for a daemon
/// that is not listed yet is refused `not_permitted`: each is waited for first.
pub(crate) fn clone_on_both(api: &Api) {
    let mut ws = api.connect();
    for daemon in *DAEMONS {
        api.wait_online(daemon, Duration::from_secs(180));
        cloned_project(api, &mut ws, daemon, REPOSITORY);
        cloned_project(api, &mut ws, daemon, SECOND_REPOSITORY);
    }
}

/// A project's git author in these tests.
pub(crate) const AUTHOR: (&str, &str) = ("Grace Hopper", "grace@example.org");

/// Saves `author` as the git author of the project `identity`, or clears it.
pub(crate) fn set_author(api: &Api, identity: &str, author: Option<(&str, &str)>) {
    let author = author.map_or(
        Value::Null,
        |(name, email)| json!({"name": name, "email": email}),
    );
    ok(
        api.connect()
            .ask(
                json!({"type":"update_project","project":identity,"patch":{"git_identity":author}}),
            )
            .expect("update_project"),
        "the project's git author",
    );
}

/// Saves `value` as the only token of the owner `octo`, under `name`, and maps the project `repo`
/// to it.
pub(crate) fn set_token(api: &Api, name: &str, value: &str) {
    let mut ws = api.connect();
    forget_tokens_of(api, &mut ws, "octo");
    ok(
        ws.ask(json!({"type":"add_github_token","name":name,"value":value,"owner":"octo"}))
            .expect("add_github_token"),
        "add_github_token",
    );
    let listed = ok(
        ws.ask(json!({"type":"list_github_tokens"}))
            .expect("list_github_tokens"),
        "list_github_tokens",
    );
    map_project(&mut ws, IDENTITY, &token_id(&listed, name));
}

/// [`clone_on_both`], and what a worker of either project needs (#2816, FR-008): a token the fake
/// GitHub accepts and a git author. Without them its start is refused `access_missing`.
pub(crate) fn ready_on_both(api: &Api) {
    clone_on_both(api);
    set_token(api, "workers", "fake-good-workers");
    // The second project has no token of its own: it uses the one of its owner.
    for identity in [IDENTITY, SECOND_IDENTITY] {
        set_author(api, identity, Some(AUTHOR));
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
    for daemon in *DAEMONS {
        assert!(!text.contains(daemon), "{what} names {daemon}: {text}");
    }
    // The display names scripts/e2e/e2e-kind-daemons.sh gives them.
    assert!(
        !text.contains("e2e-daemon-"),
        "{what} names a daemon: {text}"
    );
}

/// The binding files of every daemon's AI CLIs, with the daemon each is on.
pub(crate) fn bindings(cluster: &Cluster) -> BTreeSet<(String, String)> {
    DAEMONS
        .into_iter()
        .flat_map(|daemon| {
            binding_files_in(cluster, daemon)
                .into_iter()
                .map(move |file| (daemon.to_owned(), file))
        })
        .collect()
}

/// Starts `task` and returns its unit and its worker's tool server, on whichever daemon it landed.
pub(crate) fn start(
    cluster: &Cluster,
    api: &Api,
    coordinator: &Running<'_>,
    task: &str,
) -> (String, Tools, PortForward) {
    let worker = start_worker(cluster, api, coordinator, task);
    let (tools, forward) = tools_in(cluster, api, &worker.daemon, &worker.binding);
    (worker.unit, tools, forward)
}

/// A worker `start_task` started: its unit, the daemon it runs on and its AI CLI's MCP
/// binding file.
pub(crate) struct Worker {
    pub(crate) unit: String,
    pub(crate) daemon: String,
    pub(crate) binding: String,
}

/// Starts `task` and finds its worker, on whichever daemon it landed.
pub(crate) fn start_worker(
    cluster: &Cluster,
    api: &Api,
    coordinator: &Running<'_>,
    task: &str,
) -> Worker {
    let before = bindings(cluster);
    let started = coordinator.tools.call("start_task", json!({"task": task}));
    assert_no_daemon_names("start_task", &started);
    let unit = started["unit"].as_str().expect("a unit").to_owned();
    let (daemon, binding) = api.until(
        "the worker's MCP binding file",
        Duration::from_secs(60),
        || bindings(cluster).into_iter().find(|b| !before.contains(b)),
    );
    Worker {
        unit,
        daemon,
        binding,
    }
}

/// How long a worker may take from the merge of its task until it was asked for its hand-off and reported it: its
/// session, and with a pod of its own that too, may have to come back first.
const HANDS_OFF_WITHIN: Duration = Duration::from_secs(240);

/// The worker of a task in HANDOFF reports its hand-off (#3060 FR-028, #3159), once it was asked for it. The CLI of the
/// cluster is signed out, so the test calls the tool in its place, as the AI CLI that `find` gives: its daemon and
/// its binding file. That one is looked for each time, for a parked worker is brought back in a new process.
#[allow(dead_code)]
pub(crate) fn hands_off(api: &Api, find: impl Fn() -> Option<(String, String)>) {
    let last = RefCell::new("nothing".to_owned());
    let why = || format!("the last answer was {}", last.borrow());
    let what = "the report of the hand-off";
    let said = api.until_explained(what, HANDS_OFF_WITHIN, why, || {
        let (daemon, file) = find()?;
        let (tools, _forward) = try_tools_in(&api.cluster, api, &daemon, &file)?;
        let report = json!({"prs_merged":true,"issue":"closed","body":"it said hello"});
        let said = tools.try_result("report_hand_off", report)?;
        last.replace(said.to_string());
        (said["isError"] == false).then_some(said)
    });
    assert!(said["structuredContent"]["task"].is_string(), "{said}");
}

/// A task in REVIEW/SHIP and its pull request.
pub(crate) struct Reviewed {
    pub(crate) task: String,
    pub(crate) pr: u64,
}

/// The answer to the owner's decision about `item` at `head`.
pub(crate) fn decide(api: &Api, item: &Reviewed, decision: &str, head: &str) -> Value {
    let listed = api
        .connect()
        .ask(json!({"type":"subscribe"}))
        .expect("subscribe");
    let prs = listed["snapshot"]["prs"].as_array().expect("prs");
    let pr = prs.iter().find(|p| p["number"] == json!(item.pr));
    let repository = &pr.unwrap_or_else(|| panic!("no pull request: {prs:?}"))["repository"];
    let reply = api
        .connect()
        .ask(json!({"type":"decide_task","task":item.task,
        "decision":decision,"note":"rename the flag",
        "heads":[{"repository":repository,"number":item.pr,"head":head}]}));
    reply.expect("decide_task")
}

/// The merge requests the fake GitHub got for pull request `number`.
pub(crate) fn merges(api: &Api, number: u64) -> usize {
    let path = format!("/repos/{REPO}/pulls/{number}/merge");
    let seen = api.fake_control("/__requests", None);
    let seen = seen.as_array().expect("requests");
    seen.iter()
        .filter(|r| r["method"] == "PUT" && r["path"] == json!(path))
        .count()
}
