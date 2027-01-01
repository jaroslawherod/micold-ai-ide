//! ci-reads: no test files
//!
//! A start of a task reads its project's flow from GitHub, checks it with the framework itself and fixes
//! it for the task (#3060 US4, US7: T037, T038, T039, T039a), over a real orchestrator, a played listener
//! and real daemons, and the store on both of its dialects.

use micold_core::coordination::task_flow::digest;
use micold_core::platform::client_api::flow_refusal::{FlowRefusal, FlowUnread};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::trackers::github::GithubRepo;
use micold_daemon::trackers::github_http::{GhRest, NoAnswer};
use micold_orchestrator::coordination::flow_source::Repository;
use micold_orchestrator::coordination::operations::start_task::{admit, claim, link_start};
use micold_orchestrator::coordination::queue_store::{SqlQueueStore, StoredTask};
use micold_orchestrator::coordination::task_flows_store::{
    FixedFlow, SqlTaskFlowsStore, StoredFlow,
};

use super::worker_tuning_write::object;
use super::*;
use crate::board::{each, World};
use crate::ws_default_models::starts::{Coordinator, Rig, PROJECT};
use crate::ws_support::Ws;

pub(super) const FLOW: &str = ".micold/flow/flow.toml";
const WORKER: &str = ".micold/prompts/worker.md";
pub(super) const LIGHT: &str = "framework = 1\npreset = \"light\"\n";
/// A step of the project in place of the preset's review.
const REVIEW: &str =
    "framework = 1\npreset = \"light\"\n[actions.review]\nreplace = { step = \"mine\" }\n";

/// What `fill` puts into an empty folder becomes all that the default branch of `repo` has, in one
/// commit; the commit.
pub(super) fn publish(repos: &Path, repo: &str, fill: impl FnOnce(&Path)) -> String {
    let work = tempfile::tempdir().unwrap();
    let bare = repos.join(format!("{repo}.git"));
    git(
        repos,
        &[
            "clone",
            "-q",
            bare.to_str().unwrap(),
            work.path().to_str().unwrap(),
        ],
    );
    git(work.path(), &["rm", "-rfq", "--ignore-unmatch", "."]);
    fill(work.path());
    git(work.path(), &["add", "-A", "-f"]);
    git(work.path(), &["commit", "-qm", "the flow", "--allow-empty"]);
    git(work.path(), &["push", "-q", "origin", "HEAD:main"]);
    git(work.path(), &["rev-parse", "HEAD"])
}

pub(super) fn write(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn framework() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow")
}

pub(super) async fn stored(dir: &Path, task: &str) -> StoredTask {
    let task = task.to_owned();
    read(dir, move |db| {
        let queue = SqlQueueStore::new(db, TenantId::default());
        queue.get(&task).unwrap().unwrap()
    })
    .await
}

pub(super) async fn flow_of(dir: &Path, task: &str) -> Option<StoredFlow> {
    let task = task.to_owned();
    read(dir, move |db| {
        SqlTaskFlowsStore::new(db, TenantId::default())
            .get(&task)
            .unwrap()
    })
    .await
}

/// What the bundle of `flow` says at `pointer`.
fn said(flow: &StoredFlow, pointer: &str) -> Value {
    let bundle: Value = serde_json::from_str(&flow.bundle).unwrap();
    bundle.pointer(pointer).cloned().unwrap_or_default()
}

/// The steps that the flow has for `action`.
fn steps(flow: &StoredFlow, action: &str) -> String {
    let bundle: Value = serde_json::from_str(&flow.bundle).unwrap();
    let mut all = bundle["actions"].as_array().unwrap().iter();
    all.find(|a| a["action"] == action).unwrap().to_string()
}

impl Stand {
    /// [`publish`] in the harness repository of project [`A`].
    pub(super) fn has_flow(&self, files: &[(&str, &str)]) -> String {
        publish(self.listener.hub.path(), "acme/a", |root| {
            write(root, files)
        })
    }

    /// A task for issue `number`.
    async fn for_issue(&self, office: &Office, title: &str, number: u64) -> String {
        let args =
            json!({"project": A, "title": title, "brief": "go", "issue": {"number": number}});
        let made = self.call(office, "enqueue_task", args).await.unwrap();
        made["id"].as_str().unwrap().to_owned()
    }

    pub(super) async fn begins(
        &self,
        office: &Office,
        task: &str,
    ) -> Result<Value, CoordinatorCallError> {
        self.call(office, "start_task", json!({ "task": task }))
            .await
    }

    /// The refusal of a start of `task`, which leaves the task in TODO without a flow, and the card
    /// with the reason.
    pub(super) async fn refused(
        &self,
        office: &Office,
        task: &str,
    ) -> (CoordinatorCallError, FlowRefusal) {
        let error = self.begins(office, task).await.unwrap_err();
        let of_task = stored(self.dir(), task).await;
        assert_eq!(of_task.phase_text(), "todo", "{error:?}");
        assert_eq!(flow_of(self.dir(), task).await, None, "{error:?}");
        let kept = of_task
            .flow_refusal
            .unwrap_or_else(|| panic!("nothing kept: {error:?}"));
        assert_eq!(
            (&*error.code, &error.message),
            (kept.code(), &kept.message())
        );
        (error, kept)
    }
}

/// US4.1, US4.2, FR-014, FR-015: all files come from one commit, and what the task gets is the flow the
/// check command makes of them, with the facts of the task.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_fixes_the_flow_of_one_commit_with_the_facts_of_its_task() {
    let (stand, office) = Stand::with_office().await;
    let commit = stand.has_flow(&[
        (FLOW, REVIEW),
        (".micold/flow/steps/mine/step.toml",
            "kind = \"review\"\nrubric = \"texts/rubric.md\"\n[harness]\nskills = [\"house\"]\nmcp = [\"tracker\"]\n"),
        (".micold/flow/steps/mine/texts/rubric.md", "Look at \u{fc}bung.\n"),
        (WORKER, "Speak plainly.\n"),
        (".claude/skills/house/SKILL.md", "---\nname: house\ndescription: The style.\n---\nTabs.\n"),
        (".claude/skills/other/SKILL.md", "not used"),
        (".mcp.json", r#"{"mcpServers": {"tracker": {"command": "tracker"}}}"#),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    stand.listener.github.label("acme/a", 41, &["docs", "Bug"]);
    let task = stand.for_issue(&office, "one", 41).await;
    let before = stand.listener.github.requests().len();
    stand.begins(&office, &task).await.unwrap();

    let flow = flow_of(stand.dir(), &task).await.unwrap();
    assert_eq!(
        (&flow.commit, flow.start, &*flow.harness),
        (&commit, 1, "a")
    );
    assert_eq!(flow.digest, digest(&flow.bundle, &flow.context));
    let review = steps(&flow, "review");
    assert!(
        review.contains("mine") && review.contains("house"),
        "{review}"
    );
    assert!(
        flow.bundle.contains("Look at \u{fc}bung."),
        "{}",
        flow.bundle
    );
    assert!(said(&flow, "/worker_prompt")
        .to_string()
        .contains("Speak plainly."));
    let context: Value = serde_json::from_str(&flow.context).unwrap();
    let want = json!({"format": 1, "task": task, "start": 1,
        "issue": {"repository": "acme/a", "number": 41}, "labels": ["docs", "Bug"], "fast_path": false,
        "repositories": [{"label": "a", "base": "main", "harness": true}]});
    assert_eq!(context, want);

    // The branch is read once, and all that follows is of its commit.
    let seen = stand.listener.github.requests().split_off(before);
    let paths: Vec<&str> = seen
        .iter()
        .filter_map(|r| r.path.strip_prefix("/repos/acme/a/git/"))
        .collect();
    assert_eq!(
        paths.iter().filter(|p| p.starts_with("ref/")).count(),
        1,
        "{paths:?}"
    );
    let hub = stand.listener.hub.path().join("acme/a.git");
    let of_commit = git(&hub, &["ls-tree", "-r", "-t", &commit]);
    for path in paths.iter().filter(|p| !p.starts_with("ref/")) {
        let sha = path.rsplit('/').next().unwrap();
        assert!(sha == commit || of_commit.contains(sha), "{path}");
    }
    assert!(!seen.iter().any(|r| r
        .path
        .ends_with(git(&hub, &["rev-parse", &format!("{commit}:src/main.rs")]).trim())));

    // What the developer's own check command makes of the same files.
    let copy = tempfile::tempdir().unwrap();
    git(copy.path(), &["clone", "-q", hub.to_str().unwrap(), "p"]);
    let own = std::process::Command::new("python3")
        .arg(framework().join("bin/micold-flow"))
        .args([
            "combine",
            "--json",
            "--commit",
            &commit,
            "--project",
            "a",
            "--root",
        ])
        .arg(copy.path().join("p"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&own.stdout).trim_end(), flow.bundle);
}

/// FR-020, SC-005: every mistake there can be stops a start with the words of the check command, all of
/// them at once; the card keeps them until a start succeeds.
#[tokio::test(flavor = "multi_thread")]
async fn every_mistake_refuses_a_start_with_the_text_of_the_check() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    // Which variables a worker has is a question of the start alone; this one stands in a case.
    let spec = json!({"project": A, "env": [{"name": "OK", "value": "1"}]});
    let spec = serde_json::from_value(spec).unwrap();
    stand.listener.settings.put(&object(), spec);
    let cases = std::fs::read_dir(framework().join("tests/mistakes")).unwrap();
    let mut cases: Vec<PathBuf> = cases
        .map(|c| c.unwrap().path())
        .filter(|c| c.is_dir())
        .collect();
    cases.sort();
    assert!(cases.len() > 30, "{cases:?}");
    for case in cases {
        let name = case.file_name().unwrap().to_string_lossy().into_owned();
        let expected = std::fs::read_to_string(case.join("expected.txt")).unwrap();
        // A warning stops nothing.
        let mistakes = expected.lines().filter(|l| !l.starts_with("warning: "));
        let expected: String = mistakes.map(|l| format!("{l}\n")).collect();
        let expected = expected.replace("{release}", env!("CARGO_PKG_VERSION"));
        let commit = publish(stand.listener.hub.path(), "acme/a", |root| {
            let all = format!("{}/.", case.display());
            let copied = std::process::Command::new("cp")
                .args(["-a", &all])
                .arg(root)
                .status();
            assert!(copied.unwrap().success());
            std::fs::remove_file(root.join("expected.txt")).unwrap();
        });
        let (error, kept) = stand.refused(&office, &task).await;
        assert_eq!(error.code, "flow_mistakes", "{name}: {error:?}");
        let FlowRefusal::Mistakes {
            commit: at,
            mistakes,
            ..
        } = kept
        else {
            panic!("{name}: {error:?}");
        };
        assert_eq!(at, commit);
        let lines: String = mistakes.iter().map(|m| m.text() + "\n").collect();
        assert_eq!(lines, expected, "{name}");
        assert!(
            error.message.ends_with(expected.trim_end()),
            "{name}: {}",
            error.message
        );
    }
    assert!(stand.workers().await.is_empty());

    stand.has_flow(&[(FLOW, LIGHT)]);
    stand.begins(&office, &task).await.unwrap();
    assert_eq!(stored(stand.dir(), &task).await.flow_refusal, None);
}

/// FR-022, FR-023: what cannot be read refuses the start and is no mistake of the project's.
#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_read_refuses_a_start_and_says_what() {
    let (stand, office) = Stand::with_office().await;
    stand.has_flow(&[(FLOW, LIGHT)]);
    let task = stand.for_issue(&office, "one", 42).await;
    let github = &stand.listener.github;
    for (path, status, want, says) in [
        (
            "/git/ref/heads/main",
            404,
            FlowUnread::NotFound,
            "the branch main",
        ),
        ("/git/ref/heads/main", 502, FlowUnread::NoAnswer, "502"),
        ("/git/trees/", 403, FlowUnread::Refused, "403"),
        ("/git/blobs/", 500, FlowUnread::NoAnswer, FLOW),
        (
            "/issues/42",
            502,
            FlowUnread::LabelsUnread,
            "the labels of issue #42",
        ),
        (
            "/issues/42",
            401,
            FlowUnread::LabelsUnread,
            "the labels of issue #42",
        ),
    ] {
        let path = format!("/repos/acme/a{path}");
        github.fail(&path, status);
        let (error, kept) = stand.refused(&office, &task).await;
        assert_eq!(error.code, "flow_unreadable", "{path}: {error:?}");
        assert!(error.message.contains(says), "{path}: {error:?}");
        assert!(
            matches!(kept, FlowRefusal::Unreadable { reason, .. } if reason == want),
            "{path}: {error:?}"
        );
        github.fail(&path, 200);
    }
    assert!(stand.workers().await.is_empty());
    stand.begins(&office, &task).await.unwrap();
    assert_eq!(stored(stand.dir(), &task).await.flow_refusal, None);
}

/// A GitHub that lists only a part of each folder.
struct PartOfAList;

impl GhRest for PartOfAList {
    fn send(&self, _: &str, path: &str, _: Option<&Value>) -> Result<(u16, Value), NoAnswer> {
        Ok((
            200,
            if path.contains("/git/trees/") {
                json!({"tree": [], "truncated": true})
            } else {
                json!({"object": {"sha": "c1"}})
            },
        ))
    }
}

/// FR-023: a part of a list is no answer that can be used. GitHub did not refuse, so nobody is sent to the
/// project's token.
#[test]
fn a_part_of_a_list_is_no_answer() {
    let repo = GithubRepo::from_remote_url("https://github.com/acme/a").unwrap();
    let github = Repository {
        repo: &repo,
        gh: &PartOfAList,
    };
    let why = github.files("main").unwrap_err();
    assert_eq!(why.reason, FlowUnread::NoAnswer);
    assert!(why.detail.contains("only a part"), "{}", why.detail);
}

/// The row of `task` that a subscribed client is sent next and that `is` so.
pub(crate) async fn row_when(ws: &mut Ws, task: &str, is: impl Fn(&Value) -> bool) -> Value {
    loop {
        for change in ws.changes().await {
            let (kind, row) = (&change["entity"]["type"], &change["entity"]["value"]);
            if kind == "task" && row["id"] == task && is(row) {
                return row.clone();
            }
        }
    }
}

/// US4.1, US4.3 to US4.5, FR-022: the client has the reason on the row of the task, every mistake with its
/// file and line, or what could not be read; a client that comes later has it too, and it goes with the
/// next start that succeeds.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_has_the_reason_of_a_refused_start_until_one_succeeds() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    let mut ws = stand.api.client().await;
    let subscribe = json!({"id": 1, "type": "subscribe"});
    let of_snapshot = |snapshot: Value| {
        let rows = snapshot["snapshot"]["tasks"].as_array().unwrap().clone();
        rows.into_iter().find(|row| row["id"] == *task).unwrap()
    };
    let before = of_snapshot(ws.ask(subscribe.clone()).await);
    assert_eq!(before["flow_refusal"], Value::Null, "{before}");

    let step = ".micold/flow/steps/mine/step.toml";
    let commit = stand.has_flow(&[
        (
            FLOW,
            "framework = 1\npreset = \"light\"\n[actions.chek]\nskip = \"no\"\n\
             [actions.review]\nafter = [{ step = \"mine\" }]\n",
        ),
        (
            step,
            "kind = \"review\"\nrubric = \"r.md\"\n[harness]\nmcp = [\"tracker\"]\n",
        ),
        (".micold/flow/steps/mine/r.md", "Look.\n"),
    ]);
    let (error, _) = stand.refused(&office, &task).await;
    let refused = |row: &Value| !row["flow_refusal"].is_null();
    let row = row_when(&mut ws, &task, refused).await;
    let why = &row["flow_refusal"];
    assert_eq!(
        (&row["phase"], &why["kind"], &why["commit"]),
        (&json!("todo"), &json!("mistakes"), &json!(commit))
    );
    let mistakes = why["mistakes"].as_array().unwrap();
    let at: Vec<_> = mistakes.iter().map(|m| (&m["file"], &m["line"])).collect();
    assert_eq!(
        at,
        [(&json!(FLOW), &json!(3)), (&json!(step), &json!(4))],
        "{why}"
    );
    for (mistake, says) in mistakes.iter().zip(["chek", "tracker"]) {
        let reason = mistake["reason"].as_str().unwrap();
        assert!(reason.contains(says), "{reason}");
        assert!(error.message.contains(reason), "{error:?}");
    }
    let mut later = stand.api.client().await;
    assert_eq!(of_snapshot(later.ask(subscribe).await), row);

    let branch = "/repos/acme/a/git/ref/heads/main";
    stand.listener.github.fail(branch, 401);
    stand.refused(&office, &task).await;
    let unreadable = |row: &Value| row["flow_refusal"]["kind"] == "unreadable";
    let row = row_when(&mut ws, &task, unreadable).await;
    let why = &row["flow_refusal"];
    assert_eq!(why["reason"], "refused", "{why}");
    assert!(why["detail"].as_str().unwrap().contains("401"), "{why}");

    stand.listener.github.fail(branch, 200);
    stand.has_flow(&[(FLOW, LIGHT)]);
    stand.begins(&office, &task).await.unwrap();
    let row = row_when(&mut ws, &task, |row| row["phase"] != "todo").await;
    assert_eq!(row["flow_refusal"], Value::Null, "{row}");
}

/// A repository that was renamed or transferred is read where GitHub says it is now.
#[tokio::test(flavor = "multi_thread")]
async fn a_renamed_harness_repository_is_read_where_it_went() {
    let (stand, office) = Stand::with_office().await;
    let commit = stand.has_flow(&[(FLOW, LIGHT)]);
    let github = &stand.listener.github;
    github.label("acme/a", 44, &["docs"]);
    let task = stand.for_issue(&office, "one", 44).await;
    github.rename("acme/a");
    stand.begins(&office, &task).await.unwrap();
    let flow = flow_of(stand.dir(), &task).await.unwrap();
    assert_eq!(flow.commit, commit);
    assert!(
        flow.context.contains(r#""labels":["docs"]"#),
        "{}",
        flow.context
    );
}

/// GitHub sends the reader of a transferred issue to another repository. Its labels there are not those of
/// the project's issue, and the number is another one.
#[tokio::test(flavor = "multi_thread")]
async fn a_transferred_issue_refuses_the_start() {
    let (stand, office) = Stand::with_office().await;
    stand.has_flow(&[(FLOW, LIGHT)]);
    let github = &stand.listener.github;
    github.transfer("acme/a", 46, "acme/b", 46);
    github.label("acme/b", 46, &["theirs"]);
    let task = stand.for_issue(&office, "one", 46).await;
    let before = github.requests().len();
    let (error, kept) = stand.refused(&office, &task).await;
    let labels = FlowUnread::LabelsUnread;
    assert!(
        matches!(kept, FlowRefusal::Unreadable { reason, .. } if reason == labels),
        "{error:?}"
    );
    assert!(
        error.message.contains("the labels of issue #46"),
        "{error:?}"
    );
    let asked = github.requests().split_off(before);
    let there = |r: &micold_e2e::trackers::fake_github::Seen| r.path.starts_with("/repositories/");
    assert!(!asked.iter().any(there), "{asked:?}");
}

/// A read that GitHub sends to another host does not go there with the token: what was asked for is not
/// found.
#[tokio::test(flavor = "multi_thread")]
async fn a_repository_that_went_to_another_host_is_not_found() {
    let (stand, office) = Stand::with_office().await;
    stand.has_flow(&[(FLOW, LIGHT)]);
    let task = stand.enqueue(&office, "one").await;
    let elsewhere = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    elsewhere.set_nonblocking(true).unwrap();
    let path = "/git/ref/heads/main";
    let to = format!(
        "http://{}/repositories/1{path}",
        elsewhere.local_addr().unwrap()
    );
    let github = &stand.listener.github;
    github.send_on(&format!("/repos/acme/a{path}"), &to);
    let (error, kept) = stand.refused(&office, &task).await;
    assert_eq!(error.code, "flow_unreadable", "{error:?}");
    let not_found = FlowUnread::NotFound;
    assert!(
        matches!(kept, FlowRefusal::Unreadable { reason, .. } if reason == not_found),
        "{error:?}"
    );
    let came = elsewhere.accept().map(|_| ()).map_err(|e| e.kind());
    assert_eq!(came, Err(std::io::ErrorKind::WouldBlock));
}

/// The issue of a task whose repository left the project is not looked for in another one, which has other
/// issues by the same numbers.
#[tokio::test(flavor = "multi_thread")]
async fn an_issue_of_a_repository_that_left_the_project_refuses_the_start() {
    let (stand, office) = Stand::with_office().await;
    stand.has_flow(&[(FLOW, LIGHT)]);
    let mut ws = stand.api.client().await;
    let add = json!({"id": 1, "type": "add_project_repository", "project": A,
        "url": "https://github.com/acme/tools"});
    let added = ws.ask(add).await;
    let projects = added["projects"].as_array().unwrap();
    let project = projects.iter().find(|p| p["identity"] == A).unwrap();
    let mut all = project["repositories"].as_array().unwrap().iter();
    let tools = all.find(|r| r["label"] == "tools").unwrap()["id"].clone();
    let task = json!({"project": A, "title": "one", "brief": "go",
        "issue": {"repository": "tools", "number": 45}});
    let task = stand.call(&office, "enqueue_task", task).await.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let remove = json!({"id": 2, "type": "remove_project_repository", "project": A,
        "repository": tools});
    let removed = ws.ask(remove).await;
    assert_eq!(removed["type"], "project_registry", "{removed}");

    let before = stand.listener.github.requests().len();
    let (error, kept) = stand.refused(&office, &task).await;
    assert!(
        matches!(
            kept,
            FlowRefusal::Unreadable {
                reason: FlowUnread::LabelsUnread,
                ..
            }
        ),
        "{kept:?}"
    );
    let says = "issue #45 of tools: the project has no repository tools any more";
    assert!(error.message.contains(says), "{error:?}");
    let asked = stand.listener.github.requests().split_off(before);
    assert!(
        !asked.iter().any(|r| r.path.contains("/issues/")),
        "{asked:?}"
    );
}

/// Research R4: a GitHub that stays silent ends the start within its bound, with time left for the check
/// and for a place.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_github_refuses_a_start_in_time() {
    let stand = Stand::start().await;
    let (stand, office) = stand.furnished_over(&[(A, "fake-good-silent-x")]).await;
    let task = stand.enqueue(&office, "one").await;
    let asked = std::time::Instant::now();
    let (_, kept) = stand.refused(&office, &task).await;
    assert!(
        asked.elapsed() < Duration::from_secs(8),
        "{:?}",
        asked.elapsed()
    );
    let silent = |k: &FlowRefusal| {
        matches!(
            k,
            FlowRefusal::Unreadable {
                reason: FlowUnread::NoAnswer,
                ..
            }
        )
    };
    assert!(silent(&kept), "{kept:?}");
}

/// A flow with a step, a skill, a prompt and a server of its own: every folder a start reads.
const RICH: &[(&str, &str)] = &[
    (FLOW, REVIEW),
    (
        ".micold/flow/steps/mine/step.toml",
        "kind = \"review\"\nrubric = \"texts/rubric.md\"\n[harness]\nskills = [\"house\"]\nmcp = [\"tracker\"]\n",
    ),
    (".micold/flow/steps/mine/texts/rubric.md", "Look.\n"),
    (WORKER, "Speak plainly.\n"),
    (
        ".claude/skills/house/SKILL.md",
        "---\nname: house\ndescription: The style.\n---\nTabs.\n",
    ),
    (".mcp.json", r#"{"mcpServers": {"tracker": {"command": "tracker"}}}"#),
];

/// #3228: with a GitHub that answers each request late, a start gets through, at the latest on the
/// second try: what the first one read of the commit is not asked for again.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_github_lets_a_start_through_by_the_second_try() {
    let (stand, office) = Stand::with_office().await;
    stand.has_flow(RICH);
    stand.listener.github.label("acme/a", 41, &["docs"]);
    let task = stand.for_issue(&office, "one", 41).await;
    stand.listener.github.slow(Duration::from_millis(500));
    if let Err(first) = stand.begins(&office, &task).await {
        assert_eq!(first.code, "flow_unreadable", "{first:?}");
        stand.begins(&office, &task).await.unwrap();
    }
    assert!(flow_of(stand.dir(), &task).await.is_some());
}

/// #3228: a start asks for the repository once, and a later one for no tree or file that it has read of
/// the commit; a change of the default branch counts at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_later_start_reads_only_what_changed_on_the_default_branch() {
    let (stand, office) = Stand::with_office().await;
    let github = &stand.listener.github;
    let mistaken = "framework = 1\npreset = \"none-such\"\n";
    stand.has_flow(&[(FLOW, mistaken), (WORKER, "Speak plainly.\n")]);
    let task = stand.enqueue(&office, "one").await;
    let asked = |before: usize| -> Vec<String> {
        let seen = github.requests().split_off(before);
        seen.into_iter().map(|r| r.path).collect()
    };
    let objects = |paths: &[String]| -> usize {
        let object = |p: &&String| p.contains("/git/trees/") || p.contains("/git/blobs/");
        paths.iter().filter(object).count()
    };
    // The CI watcher (#2905) asks for the repository too, once in 5 minutes of this stand's clock:
    // it has asked before the start's requests are counted.
    stand.clock.advance(Duration::from_secs(40));
    until("the CI watcher to read the repository", async || {
        asked(0).iter().any(|p| p.ends_with("/actions/runs"))
    })
    .await;

    let before = github.requests().len();
    let (_, kept) = stand.refused(&office, &task).await;
    let first = asked(before);
    assert!(objects(&first) > 0, "{first:?}");
    let repository = first.iter().filter(|p| *p == "/repos/acme/a").count();
    assert_eq!(repository, 1, "{first:?}");

    let before = github.requests().len();
    assert_eq!(stand.refused(&office, &task).await.1, kept);
    assert_eq!(objects(&asked(before)), 0);

    let commit = stand.has_flow(&[(FLOW, LIGHT), (WORKER, "Speak plainly.\n")]);
    let before = github.requests().len();
    stand.begins(&office, &task).await.unwrap();
    assert_eq!(flow_of(stand.dir(), &task).await.unwrap().commit, commit);
    // The prompt is the file it was.
    let changed = asked(before);
    let blobs = changed.iter().filter(|p| p.contains("/git/blobs/")).count();
    assert_eq!(blobs, 1, "{changed:?}");
}

/// Contract flow-files.md, *Limits*: a flow whose two long texts are as long as they may be is accepted
/// and stored as it is; one byte more is a mistake.
#[tokio::test(flavor = "multi_thread")]
async fn a_flow_at_both_argument_limits_is_stored_unchanged() {
    const PROMPT: usize = 98_304;
    const AGENTS: usize = 122_880;
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    let step = "kind = \"review\"\nrubric = \"rubric.md\"\n";
    let publish = |prompt: usize, rubric: usize| {
        stand.has_flow(&[
            (FLOW, REVIEW),
            (".micold/flow/steps/mine/step.toml", step),
            (".micold/flow/steps/mine/rubric.md", &"r".repeat(rubric)),
            (WORKER, &"w".repeat(prompt)),
        ])
    };
    // How much the flow itself adds to the texts is what the check says of texts that are too long.
    publish(PROMPT, AGENTS);
    let (error, _) = stand.refused(&office, &task).await;
    let bytes = |before: &str, after: &str| -> usize {
        let (_, rest) = error
            .message
            .split_once(before)
            .unwrap_or_else(|| panic!("{error:?}"));
        rest.split_once(after).unwrap().0.trim().parse().unwrap()
    };
    let prompt = 2 * PROMPT - bytes("instructions are ", " bytes");
    let rubric = 2 * AGENTS - bytes("run as an agent need ", " bytes");
    publish(prompt + 1, rubric + 1);
    let (error, _) = stand.refused(&office, &task).await;
    for over in [PROMPT + 1, AGENTS + 1] {
        assert!(
            error.message.contains(&format!(" {over} bytes")),
            "{error:?}"
        );
    }

    publish(prompt, rubric);
    stand.begins(&office, &task).await.unwrap();
    let flow = flow_of(stand.dir(), &task).await.unwrap();
    assert!(flow.bundle.contains(&"w".repeat(prompt)));
    assert!(flow.bundle.contains(&"r".repeat(rubric)));
    assert_eq!(flow.digest, digest(&flow.bundle, &flow.context));
}

/// FR-021: a variable that a worker of the project does not have is a mistake, until a user confirms it.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_whose_variable_no_worker_has_refuses_the_start() {
    let (stand, office) = Stand::with_office().await;
    // A daemon passes on what is basic (`session_env::is_basic`), which the project need not let through.
    let mut template = serde_json::to_value(template(4)).unwrap();
    template["env"] = json!([{"name": "LC_ALL", "value": "C.UTF-8"}]);
    let template = serde_json::from_value(template).unwrap();
    stand.templates.put(TEMPLATE, template);
    stand.has_flow(&[
        (FLOW, "framework = 1\npreset = \"light\"\n[actions.check]\nreplace = { step = \"mine\" }\n"),
        (".micold/flow/steps/mine/step.toml",
            "kind = \"command\"\nrun = \"true\"\nenv = [\"HOME\", \"LC_ALL\", \"CLAUDE_CODE_PLUGIN_SEED_DIR\", \"MICOLD_FLOW_TASK\", \"CI_HUB\"]\n"),
    ]);
    let task = stand.enqueue(&office, "one").await;
    let (error, _) = stand.refused(&office, &task).await;
    let line = ".micold/flow/steps/mine/step.toml:3: a worker has no variable \"CI_HUB\"";
    assert!(error.message.ends_with(line), "{error:?}");
    let spec = json!({"project": A, "env": [{"name": "CI_HUB", "value": "hub"}]});
    let spec = serde_json::from_value(spec).unwrap();
    stand.listener.settings.put(&object(), spec);
    stand.begins(&office, &task).await.unwrap();
}

/// FR-024, SC-008: nothing of the project runs in the orchestrator, whatever its files are called, and
/// what the flow adds to a start takes less than 5 s.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_runs_nothing_of_the_project_and_adds_little_time() {
    let (stand, office) = Stand::with_office().await;
    let marks = tempfile::tempdir().unwrap();
    let mark = marks.path().join("ran");
    let python = format!("open({:?}, 'w').close()\n", mark.display().to_string());
    let command = format!(
        "kind = \"command\"\nrun = \"touch {}\"\nminutes = 0\n",
        mark.display()
    );
    let mut files = vec![
        (
            FLOW,
            "framework = 1\npreset = \"light\"\n[actions.check]\nreplace = { step = \"mine\" }\n",
        ),
        (".micold/flow/steps/mine/step.toml", &command),
        (
            ".mcp.json",
            r#"{"mcpServers": {"t": {"command": "touch"}}}"#,
        ),
    ];
    for module in [
        "json.py",
        "resource.py",
        "sitecustomize.py",
        "micold_flow/__init__.py",
        "tomllib.py",
    ] {
        files.push((module, &python));
    }
    for module in [
        ".micold/flow/steps/mine/json.py",
        ".micold/flow/steps/mine/tomllib.py",
    ] {
        files.push((module, &python));
    }
    stand.has_flow(&files);
    let task = stand.enqueue(&office, "one").await;
    let mut took = Vec::new();
    for _ in 0..3 {
        let asked = std::time::Instant::now();
        let (error, _) = stand.refused(&office, &task).await;
        took.push(asked.elapsed());
        assert_eq!(error.code, "flow_mistakes");
    }
    assert!(
        took.iter().min().unwrap() < &Duration::from_secs(5),
        "{took:?}"
    );
    let correct = command.replace("minutes = 0\n", "");
    files[1].1 = &correct;
    stand.has_flow(&files);
    stand.begins(&office, &task).await.unwrap();
    assert!(!mark.exists());
}

/// #3273: auto-start, turned on while the project of a coordinator's start is still checked, is the
/// faster of the two and leaves the task to the coordinator.
#[tokio::test(flavor = "multi_thread")]
async fn auto_start_does_not_overtake_a_coordinators_start() {
    let (stand, office) = Stand::with_office().await;
    stand.has_flow(&[(FLOW, LIGHT)]);
    let github = &stand.listener.github;
    let task = stand.for_issue(&office, "one", 44).await;
    let asked = || {
        let requests = github.requests();
        let of_issue = requests.iter().filter(|r| r.path.ends_with("/issues/44"));
        of_issue.count()
    };
    let before = asked();
    // The coordinator's first read waits; every later one, auto-start's among them, does not.
    github.slow(Duration::from_secs(3));
    let overtake = async {
        until("the start reads its issue", async || asked() > before).await;
        github.slow(Duration::ZERO);
        let mut ws = stand.api.client().await;
        let rules = json!({"rules": {"auto_start": true}});
        let saved = ws
            .ask(json!({"id":1,"type":"update_project","project":A,"patch":{"kanban":rules}}))
            .await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
        until("auto-start tries the task", async || {
            stand.passes(3).await;
            asked() > before + 1
        })
        .await;
    };
    let (started, ()) = tokio::join!(stand.begins(&office, &task), overtake);
    started.unwrap();
    assert_eq!(stored(stand.dir(), &task).await.attempt, 1);
}

/// T039a, FR-013's rule: a start that Micold itself makes and that the flow refuses is told once for each
/// reason and not made again by itself; other tasks start.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_auto_start_and_first_are_told_once_for_each_reason() {
    let (stand, office) = Stand::with_office().await;
    stand.has_flow(&[(FLOW, LIGHT)]);
    let github = &stand.listener.github;
    let labels = "/repos/acme/a/issues/43";
    github.fail(labels, 502);
    let asked = || {
        github
            .requests()
            .iter()
            .filter(|r| r.path == labels)
            .count()
    };
    let failed = async || {
        let id = office.coordinator.clone();
        let all = read(stand.dir(), move |db| {
            let store = SqlMessageStore::new(db, TenantId::default());
            store.list(&id).unwrap()
        })
        .await;
        let of_kind = all
            .into_iter()
            .filter(|(m, _)| m.message.event_type.as_deref() == Some("auto_start_failed"));
        of_kind
            .map(|(m, _)| serde_json::from_str::<Value>(&m.message.body).unwrap())
            .collect::<Vec<_>>()
    };
    // The capacity watch looks every 2 s; `times` looks, with the clock going on.
    let looks = async || {
        stand.passes(10).await;
        tokio::time::sleep(Duration::from_millis(4_500)).await;
    };
    let one = stand.for_issue(&office, "one", 43).await;
    let two = stand.enqueue(&office, "two").await;
    let mut ws = stand.api.client().await;
    let rules = json!({"rules": {"auto_start": true}});
    let saved = ws
        .ask(json!({"id":1,"type":"update_project","project":A,"patch":{"kanban":rules}}))
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    looks().await;
    // One task for a look, and the looks go by the clock.
    until("the other task starts", async || {
        stand.passes(10).await;
        stand.task(&office, &two).await["phase"] != "todo"
    })
    .await;
    let told = failed().await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (&told[0]["task"], &told[0]["code"]),
        (&json!(one), &json!("flow_unreadable"))
    );
    assert!(told[0]["cause"]
        .as_str()
        .unwrap()
        .contains("the labels of issue #43"));
    let before = asked();
    looks().await;
    assert_eq!(asked(), before, "not made again by itself");

    // Its coordinator moves it: tried again, and the same reason is not told again.
    let moved = json!({"task": one, "position": 0});
    stand
        .call(&office, "reorder_task", moved.clone())
        .await
        .unwrap();
    looks().await;
    until("it is tried again", async || asked() > before).await;
    looks().await;
    assert_eq!(failed().await.len(), 1);

    // Another reason is told, once however often the files change around it.
    github.fail(labels, 200);
    for text in ["a", "b"] {
        stand.has_flow(&[(FLOW, "framework = 1\n"), ("README.md", text)]);
        stand
            .call(&office, "reorder_task", moved.clone())
            .await
            .unwrap();
        looks().await;
        until("it is told", async || failed().await.len() == 2).await;
    }
    let told = failed().await;
    assert_eq!(told[1]["code"], "flow_mistakes");
    assert!(
        told[1]["cause"]
            .as_str()
            .unwrap()
            .contains("states no preset"),
        "{told:?}"
    );

    // A user's **First** is tried once too.
    let first = json!({"id": 1, "type": "run_task_first", "task": one, "hold": []});
    let marked = ws.ask(first).await;
    assert_eq!(marked["type"], "task", "{marked}");
    looks().await;
    until("First is told", async || failed().await.len() == 3).await;
    looks().await;
    let told = failed().await;
    assert_eq!(
        (told.len(), &told[2]["first"]),
        (3, &json!(true)),
        "{told:?}"
    );
    assert_eq!(stand.task(&office, &one).await["phase"], "todo");
}

/// US7.1 to US7.3: only the harness repository's files make the flow; the choice of another harness is
/// for the next start.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_files_of_the_harness_repository_make_the_flow() {
    let mut rig = Rig::start().await;
    let repos = rig.s._dir.path().join("repos");
    fake_github::seed_repo(&repos, "max-speed/web");
    let skip = |reason: &str| format!("{LIGHT}[actions.review-plan]\nskip = \"{reason}\"\n");
    let own = |reason: &'static str| move |root: &Path| write(root, &[(FLOW, &skip(reason))]);
    let of_web = publish(&repos, "max-speed/web", own("web says so"));
    let c = rig.coordinator("api", Value::Null).await;
    let add = json!({"type":"add_project_repository","project":PROJECT,"url":"https://github.com/max-speed/web"});
    let added = rig.ask(add).await;
    let projects = added["projects"].as_array().unwrap();
    let repositories =
        projects.iter().find(|p| p["identity"] == PROJECT).unwrap()["repositories"].clone();
    // The daemon has both.
    rig.ask(json!({"type":"add_project","daemon":"d1","url":"https://github.com/max-speed/web"}))
        .await;
    let harness = async |rig: &mut Rig, at: usize| {
        let set = json!({"type":"set_project_harness","project":PROJECT,"repository":repositories[at]["id"]});
        rig.ask(set).await;
    };
    let start = async |rig: &Rig, c: &Coordinator, title: &str| {
        let task = json!({"project":PROJECT,"title":title,"brief":"go"});
        let task = rig.call(c, "enqueue_task", task).await["id"]
            .as_str()
            .unwrap()
            .to_owned();
        rig.call(c, "start_task", json!({"task":task})).await;
        let flow = flow_of(rig.api.orchestrator.dir.path(), &task)
            .await
            .unwrap();
        (task, flow)
    };

    // Its harness has no flow files: the preset, whatever the other repository says.
    let (first, preset) = start(&rig, &c, "one").await;
    assert_eq!(preset.harness, "app");
    assert!(!preset.bundle.contains("web says so"), "{}", preset.bundle);
    assert!(!steps(&preset, "review").contains("mine"));
    let context: Value = serde_json::from_str(&preset.context).unwrap();
    let marks = |context: &Value| {
        context["repositories"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["label"].clone(), r["base"].clone(), r["harness"].clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        marks(&context),
        [
            (json!("app"), json!("main"), json!(true)),
            (json!("web"), json!("main"), json!(false))
        ]
    );

    let of_app = publish(&repos, "max-speed/app", own("app says so"));
    let (_, flow) = start(&rig, &c, "two").await;
    assert_eq!(flow.commit, of_app);
    assert!(flow.bundle.contains("app says so") && !flow.bundle.contains("web says so"));

    // The branch in the project's settings is that of the repository it was entered for.
    let develop = std::process::Command::new("git")
        .arg("--git-dir")
        .arg(repos.join("max-speed/app.git"))
        .args(["branch", "develop", "main"])
        .status();
    assert!(develop.unwrap().success());
    let branch =
        json!({"type":"update_project","project":PROJECT,"patch":{"default_branch":"develop"}});
    let saved = rig.ask(branch).await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    harness(&mut rig, 1).await;
    let (_, flow) = start(&rig, &c, "three").await;
    assert_eq!((&*flow.harness, &flow.commit), ("web", &of_web));
    let context: Value = serde_json::from_str(&flow.context).unwrap();
    assert_eq!(
        marks(&context),
        [
            (json!("app"), json!("develop"), json!(false)),
            (json!("web"), json!("main"), json!(true))
        ]
    );
    assert!(flow.bundle.contains("web says so") && !flow.bundle.contains("app says so"));
    // A task that runs keeps what it got.
    let kept = flow_of(rig.api.orchestrator.dir.path(), &first).await;
    assert_eq!(kept.as_ref(), Some(&preset));
}

/// FR-023: a harness repository that is not on GitHub refuses the start and is named.
#[tokio::test(flavor = "multi_thread")]
async fn a_harness_that_is_not_on_github_refuses_the_start() {
    let project = "remote:gitlab.com/max-speed/app";
    let mut rig = Rig::start_on(project, crate::access_start::URL).await;
    let c = rig.coordinator_over(project, "api", Value::Null).await;
    let task = json!({"project":project,"title":"one","brief":"go"});
    let task = rig.call(&c, "enqueue_task", task).await["id"].clone();
    // The daemon's first facts, which give it room, may not be in.
    until("the flow is judged", async || {
        let answer = rig.once(&c, "start_task", json!({ "task": task })).await;
        answer.is_err_and(|e| e.code == "flow_unreadable")
    })
    .await;
    let start = json!({ "task": task });
    let refused = rig.once(&c, "start_task", start).await.unwrap_err();
    assert!(
        refused
            .message
            .contains("repository app is not on github.com"),
        "{refused:?}"
    );
}

fn flow(commit: &str) -> FixedFlow {
    FixedFlow {
        commit: commit.to_owned(),
        bundle: json!({ "of": commit }).to_string(),
        ..FixedFlow::of_a_test()
    }
}

fn flows(w: &World) -> SqlTaskFlowsStore {
    SqlTaskFlowsStore::new(Arc::clone(&w.db), TenantId::default())
}

/// FR-015, research R5: a start replaces the flow of the last one, and counts.
#[test]
fn a_new_start_replaces_the_flow() {
    each(|w| {
        let task = w.add("a", "one", None);
        let selection = ["a".to_owned()];
        let mut digests = Vec::new();
        for (n, commit) in (1..).zip(["c1", "c2"]) {
            claim(&w.env(), "c1", &selection, &task, false, flow(commit)).unwrap();
            let stored = flows(&w).get(&task).unwrap().unwrap();
            assert_eq!((stored.start, &*stored.commit), (n, commit));
            assert_eq!(stored.bundle, flow(commit).bundle);
            assert_eq!(stored.digest, digest(&stored.bundle, &stored.context));
            let context: Value = serde_json::from_str(&stored.context).unwrap();
            assert_eq!(context["start"], n);
            digests.push(stored.digest);
            let failed = CoordinatorCallError::new("start_failed", "no");
            link_start(&w.env(), &task, Err(failed)).unwrap_err();
        }
        assert_ne!(digests[0], digests[1]);
    });
}

/// Research R5: the claim and the flow are one transaction, so there is no started task without a flow
/// and no flow of a start that was refused.
#[test]
fn the_flow_is_stored_with_the_claim_or_not_at_all() {
    each(|w| {
        let selection = ["a".to_owned()];
        let (task, other) = (w.add("a", "one", None), w.add("a", "two", None));
        let run = |sql: &'static str| {
            let ran =
                w.db.block_on(async { sqlx::raw_sql(sql).execute(w.db.pool()).await });
            ran.unwrap().unwrap();
        };
        run("ALTER TABLE task_flows RENAME TO task_flows_gone");
        let failed = admit(&w.env(), "c1", &selection, &task, false, &mut |_| {
            Ok(flow("c1"))
        });
        assert_eq!(failed.unwrap_err().code, "internal");
        assert_eq!(w.phase(&task), "todo", "no claim without its flow");
        run("ALTER TABLE task_flows_gone RENAME TO task_flows");

        // The board moves while the project is judged: the claim judges it again.
        let mut limits = micold_core::coordination::kanban::KanbanDefaults::default();
        limits.limits.plan = 1;
        w.queue.set_kanban(limits);
        let mut moved = |_: &str| {
            w.start(&other);
            Ok(flow("c1"))
        };
        let refused = admit(&w.env(), "c1", &selection, &task, false, &mut moved).unwrap_err();
        assert_eq!(refused.code, "no_capacity");
        assert_eq!(flows(&w).get(&task).unwrap(), None);
        assert_eq!(w.phase(&task), "todo");
        assert_eq!(w.queue.get(&task).unwrap().unwrap().flow_refusal, None);
    });
}

/// Research R5, *Both ways through `admit`*: the rules refuse the start as the board stands, and let it
/// through a moment later. The task is judged then as any other: it gets its flow with its place, and
/// with mistakes in the files it stays in TODO.
#[test]
fn a_board_that_moves_between_the_two_looks_starts_no_task_without_a_flow() {
    let dir = tempfile::tempdir().unwrap();
    let db = micold_orchestrator::platform::store::StoreHandle::open_sqlite(dir.path()).unwrap();
    let w = crate::board::on(&db, Arc::default());
    let selection = ["a".to_owned()];
    let first = w.add("a", "one", None);
    let task = w.add("a", "two", Some(&first));
    // The first write of a refused start comes between the looks: the dependency goes with it.
    let moves = "CREATE TRIGGER moves AFTER UPDATE OF start_refusal ON queue_tasks BEGIN \
         UPDATE queue_tasks SET after_task = NULL; END";
    let run = |sql: &'static str| {
        let ran = db.block_on(async { sqlx::query(sql).execute(db.pool()).await });
        ran.unwrap().unwrap();
    };
    let mistakes = FlowRefusal::Mistakes {
        commit: "c1".to_owned(),
        mistakes: Vec::new(),
        more: 0,
    };
    let mut judged = 0;
    let mut start = |answer: Result<FixedFlow, FlowRefusal>| {
        admit(&w.env(), "c1", &selection, &task, false, &mut |_| {
            judged += 1;
            answer.clone().map_err(Into::into)
        })
    };
    let waits = start(Ok(flow("c1"))).unwrap_err();
    assert_eq!(
        waits.code, "task_waiting",
        "the rules answer, not the judge"
    );
    run(moves);
    let refused = start(Err(mistakes)).unwrap_err();
    assert_eq!(
        (&*refused.code, w.phase(&task)),
        ("flow_mistakes", "todo".to_owned())
    );
    assert_eq!(flows(&w).get(&task).unwrap(), None);
    let again =
        "UPDATE queue_tasks SET after_task = (SELECT id FROM queue_tasks WHERE title = 'one') \
         WHERE title = 'two'";
    run(again);
    start(Ok(flow("c2"))).unwrap();
    assert_eq!(judged, 2, "each once");
    assert_eq!(flows(&w).get(&task).unwrap().unwrap().commit, "c2");
}
