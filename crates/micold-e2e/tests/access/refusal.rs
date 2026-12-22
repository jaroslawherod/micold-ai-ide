//! US2 (T013): a start that could not work is refused before anything is created, with every reason,
//! and works after the setting is saved; with no author on the project the worker goes to the daemon
//! that has one. The last test is the control: a user's own session starts without any of it, and
//! the checks a worker passes fail there, so they do tell access from no access.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use micold_e2e::cluster::Cluster;
use micold_e2e::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::gh;
use crate::harness::{edit_config, GateOfOne};
use crate::rig::{
    assert_no_daemon_names, bindings, clone_on_both, end_workers, start_worker, Running, Worker,
};
use crate::session::{clear_token, enqueue, run_in, set_author, set_token, stamp, AUTHOR};
use crate::support::{
    claude_sessions_lock, cloned_project, container_of, ok, restart_daemon, Api, DAEMONS, IDENTITY,
};
use crate::worker::missing_access;

/// The author only [`DAEMONS`]`[1]` has.
const DAEMON_AUTHOR: (&str, &str) = ("Daemon One", "daemon-one@example.org");

fn opened(test: &str) -> Option<Api> {
    let cluster = cluster_or_skip(test)?;
    cluster
        .wait_ready(Duration::from_secs(180))
        .expect("the orchestrator pod is Ready");
    let api = Api::open(&cluster);
    clone_on_both(&api);
    Some(api)
}

/// Every location and session the client API lists.
fn listed(api: &Api) -> BTreeSet<String> {
    let reply = api
        .connect()
        .ask(json!({"type":"subscribe"}))
        .expect("subscribe");
    ["locations", "sessions"]
        .iter()
        .flat_map(|kind| {
            reply["snapshot"][kind]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|row| row["id"].as_str().map(str::to_owned))
        .collect()
}

/// The error `start_task` refuses `task` with, after checking that it created nothing: no worktree,
/// no session, no branch, and the task still waits. A start that went through is ended first.
fn refused(api: &Api, coordinator: &Running<'_>, task: &str) -> Value {
    let before = listed(api);
    let result = coordinator
        .tools
        .result("start_task", json!({"task": task}));
    if result["isError"] != json!(true) {
        let unit = result["structuredContent"]["unit"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        end_workers(coordinator, &[unit]);
        panic!("start_task was not refused: {result}");
    }
    assert_no_daemon_names("the refusal", &result);
    let made: Vec<String> = listed(api).difference(&before).cloned().collect();
    assert!(made.is_empty(), "a refused start created {made:?}");
    let branch = format!("task-{}", task.split('-').next().unwrap_or(task));
    let mut ws = api.connect();
    for daemon in DAEMONS {
        let project = format!("{daemon}:{IDENTITY}");
        let branches = ws
            .ask(json!({"type":"list_branches","daemon":daemon,"project":project}))
            .expect("list_branches");
        assert_ne!(branches["type"], "error", "{branches}");
        assert!(
            !branches.to_string().contains(&branch),
            "a refused start made the branch {branch}: {branches}"
        );
    }
    let queue = coordinator.tools.call("list_queue", json!({}));
    let row = queue["tasks"]
        .as_array()
        .and_then(|rows| rows.iter().find(|t| t["id"] == json!(task)))
        .unwrap_or_else(|| panic!("{task} is not queued: {queue}"));
    assert_eq!(row["phase"], json!("todo"), "{row}");
    result["structuredContent"]["error"].clone()
}

/// What an `access_missing` refusal says is missing.
fn missing(error: &Value) -> Vec<Value> {
    assert_eq!(error["code"], json!("access_missing"), "{error}");
    assert_eq!(error["access"]["project"], json!("repo"), "{error}");
    error["access"]["missing"]
        .as_array()
        .unwrap_or_else(|| panic!("no missing items: {error}"))
        .clone()
}

#[test]
fn a_start_with_no_token_or_no_author_is_refused_until_both_are_saved() {
    let Some(api) = opened("access::refusal_missing") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let stamp = stamp();
    let coordinator = Running::start(&api.cluster, &api, &format!("missing-{stamp}"), &[IDENTITY]);
    let task = enqueue(&coordinator, &format!("missing {stamp}"));
    let token = json!({"item":"token","repository":"repo","reason":"none"});
    let author = json!({"item":"author"});

    clear_token(&api);
    set_author(&api, None);
    let both = missing(&refused(&api, &coordinator, &task));
    assert_eq!(both, [token.clone(), author.clone()]);

    set_author(&api, Some(AUTHOR));
    assert_eq!(missing(&refused(&api, &coordinator, &task)), [token]);

    set_token(
        &api,
        &format!("missing-{stamp}"),
        &format!("fake-good-missing-{stamp}"),
    );
    set_author(&api, None);
    assert_eq!(missing(&refused(&api, &coordinator, &task)), [author]);

    // The setting saved, the same task starts: nothing was restarted.
    set_author(&api, Some(AUTHOR));
    let worker = start_worker(&api.cluster, &api, &coordinator, &task);
    end_workers(&coordinator, &[worker.unit]);
}

#[test]
fn a_token_github_rejects_is_refused_and_a_silent_github_is_not() {
    let Some(api) = opened("access::refusal_token") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let stamp = stamp();
    set_author(&api, Some(AUTHOR));
    let coordinator = Running::start(&api.cluster, &api, &format!("token-{stamp}"), &[IDENTITY]);
    let task = enqueue(&coordinator, &format!("token {stamp}"));
    for (value, reason) in [
        ("fake-401".to_owned(), "rejected"),
        (format!("fake-good-ro-{stamp}"), "cannot_push"),
    ] {
        let name = format!("{reason}-{stamp}");
        set_token(&api, &name, &value);
        let error = refused(&api, &coordinator, &task);
        assert_eq!(
            missing(&error),
            [json!({"item":"token","repository":"repo","reason":reason,"names":[name]})]
        );
        assert!(
            !error.to_string().contains(&value),
            "a refusal has a token's value"
        );
    }

    // GitHub gives no answer: the token is not verified, and the start goes on.
    set_token(
        &api,
        &format!("silent-{stamp}"),
        &format!("fake-good-silent-{stamp}"),
    );
    let worker = start_worker(&api.cluster, &api, &coordinator, &task);
    end_workers(&coordinator, &[worker.unit]);
}

/// `octo/second` as a second repository of the project; taken away when the test ends.
struct SecondRepository<'a>(&'a Api, String);

impl<'a> SecondRepository<'a> {
    fn add(api: &'a Api) -> Self {
        let reply = ok(
            api.connect()
                .ask(json!({"type":"add_project_repository","project":IDENTITY,
                    "url":"https://github.com/octo/second"}))
                .expect("add_project_repository"),
            "add_project_repository",
        );
        let id = reply["project_repositories"]
            .as_array()
            .and_then(|rows| rows.iter().find(|p| p["identity"] == json!(IDENTITY)))
            .and_then(|p| p["repositories"].as_array())
            .and_then(|rows| rows.iter().find(|r| r["label"] == json!("second")))
            .and_then(|r| r["id"].as_str())
            .unwrap_or_else(|| panic!("the second repository is not listed: {reply}"))
            .to_owned();
        Self(api, id)
    }
}

impl Drop for SecondRepository<'_> {
    fn drop(&mut self) {
        let reply = self.0.connect().ask(
            json!({"type":"remove_project_repository","project":IDENTITY,"repository":self.1}),
        );
        if !std::thread::panicking() {
            ok(reply.expect("remove_project_repository"), "remove");
        }
    }
}

/// M1 only: M2 gives such a worker each repository's token and replaces this test.
#[test]
fn a_project_with_several_repositories_is_refused_and_nothing_is_created() {
    let Some(api) = opened("access::refusal_several") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let stamp = stamp();
    set_author(&api, Some(AUTHOR));
    set_token(
        &api,
        &format!("several-{stamp}"),
        &format!("fake-good-several-{stamp}"),
    );
    let _second = SecondRepository::add(&api);
    let coordinator = Running::start(&api.cluster, &api, &format!("several-{stamp}"), &[IDENTITY]);
    let task = enqueue(&coordinator, &format!("several {stamp}"));
    let error = refused(&api, &coordinator, &task);
    assert_eq!(error["code"], json!("several_repositories"), "{error}");
}

const GIT_FILE: &str = "\"$(dirname \"$f\")/gitconfig\"";

/// [`DAEMONS`]`[1]` has an author in its `[git] config_file` while this is alive; [`DAEMONS`]`[0]`
/// has none. Setting it restarts that daemon, which reads the setting only when it starts.
struct AuthorOnOne<'a>(&'a Api);

impl<'a> AuthorOnOne<'a> {
    fn set(api: &'a Api) -> Self {
        let (name, email) = DAEMON_AUTHOR;
        let made = Self(api);
        edit_config(
            api,
            DAEMONS[1],
            &format!(
                "git config --file {GIT_FILE} user.name '{name}' && \
                 git config --file {GIT_FILE} user.email '{email}' && \
                 {{ grep -q '^\\[git\\]$' \"$f\" || \
                 printf '\\n[git]\\nconfig_file = \"%s\"\\n' {GIT_FILE} >>\"$f\"; }}"
            ),
        );
        restart_daemon(api, DAEMONS[1]);
        made
    }
}

impl Drop for AuthorOnOne<'_> {
    /// The setting stays and its file names nobody, which is no author: no second restart.
    fn drop(&mut self) {
        let emptied = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            edit_config(self.0, DAEMONS[1], &format!(": >{GIT_FILE}"));
        }));
        assert!(
            emptied.is_ok() || std::thread::panicking(),
            "the daemon's author was not taken away"
        );
    }
}

/// Waits until a start could count on the daemon's author, or gives up: the start then says so.
fn author_is_known(coordinator: &Running<'_>) {
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(30) {
        let answer = coordinator
            .tools
            .result("start_capacity", json!({"project":"repo"}));
        if answer["structuredContent"]["access"]["author"] == json!("present") {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The worker is on the daemon with the author, and commits as that author.
fn assert_on_the_author(cluster: &Cluster, worker: &Worker, what: &str) {
    assert_eq!(
        worker.container,
        container_of(DAEMONS[1]),
        "{what} is on the daemon with no author"
    );
    let (name, email) = DAEMON_AUTHOR;
    let committed = run_in(
        cluster,
        worker,
        "git commit --allow-empty -qm author && git log -1 --format='%an <%ae>|%cn <%ce>'",
    );
    let who = format!("{name} <{email}>|{name} <{email}>");
    assert_eq!(committed, (true, who), "{what}");
}

#[test]
fn with_no_author_on_the_project_every_worker_goes_to_the_daemon_that_has_one() {
    let Some(api) = opened("access::refusal_placement") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let stamp = stamp();
    set_author(&api, None);
    set_token(
        &api,
        &format!("placed-{stamp}"),
        &format!("fake-good-placed-{stamp}"),
    );
    let _author = AuthorOnOne::set(&api);
    clone_on_both(&api);
    let coordinator = Running::start(&api.cluster, &api, &format!("placed-{stamp}"), &[IDENTITY]);
    author_is_known(&coordinator);
    // The first start sees two equal daemons, the second one with more room on the other.
    let mut units = Vec::new();
    for nth in ["the first worker", "the second worker"] {
        let task = enqueue(&coordinator, &format!("{nth} {stamp}"));
        let worker = start_worker(&api.cluster, &api, &coordinator, &task);
        units.push(worker.unit.clone());
        assert_on_the_author(&api.cluster, &worker, nth);
    }
    end_workers(&coordinator, &units);
    drop(coordinator);

    // Room for one worker on each: the author's daemon full, the other one's room does not count.
    let _gate = GateOfOne::set(&api);
    clone_on_both(&api);
    let coordinator = Running::start(&api.cluster, &api, &format!("full-{stamp}"), &[IDENTITY]);
    author_is_known(&coordinator);
    let task = enqueue(&coordinator, &format!("fills it {stamp}"));
    let worker = start_worker(&api.cluster, &api, &coordinator, &task);
    assert_on_the_author(&api.cluster, &worker, "the worker that fills the daemon");
    let next = enqueue(&coordinator, &format!("no room {stamp}"));
    let error = refused(&api, &coordinator, &next);
    end_workers(&coordinator, &[worker.unit]);
    assert_eq!(error["code"], json!("no_capacity"), "{error}");
}

/// The control: passes with and without the feature.
#[test]
fn a_users_session_starts_with_no_access_and_the_checks_fail_in_it() {
    let Some(api) = opened("access::refusal_control") else {
        return;
    };
    let _alone = claude_sessions_lock();
    gh::reaches_the_fake(&api.cluster);
    clear_token(&api);
    set_author(&api, None);
    let daemon = DAEMONS[0];
    let mut ws = api.connect();
    let project = cloned_project(&api, &mut ws, daemon, "https://github.com/octo/repo");
    let before = bindings(&api.cluster);
    let created = ok(
        ws.ask(
            json!({"type":"create_session","daemon":daemon,"project":project,
            "location":format!("{project}#"),"kind":{"provider":"claude_code"}}),
        )
        .expect("create_session"),
        "a user's session with no token and no author",
    );
    let session = created["session"].as_str().expect("a session").to_owned();
    let (container, binding) = api.until(
        "the session's MCP binding file",
        Duration::from_secs(60),
        || {
            bindings(&api.cluster)
                .into_iter()
                .find(|b| !before.contains(b))
        },
    );
    let own = Worker {
        unit: String::new(),
        container,
        binding,
    };
    let failed = missing_access(&api, &api.cluster, &own, "");
    ok(
        api.connect()
            .ask(json!({"type":"end_session","daemon":daemon,"session":session}))
            .expect("end_session"),
        "end_session",
    );
    for check in [
        "gh is not signed in",
        "the commit is not the project's author's",
        "the branch was not pushed",
    ] {
        assert!(
            failed.iter().any(|f| f.starts_with(check)),
            "a session with no access passed \"{check}\": {failed:?}"
        );
    }
}
