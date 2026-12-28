//! A worker runs by the flow that its task got at the start (#3060 US3: T053), over a real orchestrator, a
//! played listener and real daemons. The stand-in `claude` records what it was launched with; the test
//! then does what a worker does with it: it calls the flow framework's own runner and follows its answers.

use std::collections::{BTreeMap, BTreeSet};

use micold_core::coordination::task_flow::digest;
use micold_core::coordination::unit::UnitState;
use micold_core::platform::client_api::flow_refusal::FlowRefusal;
use micold_orchestrator::coordination::queue::task_branch;
use micold_orchestrator::coordination::queue_store::StoredTask;
use micold_orchestrator::coordination::task_flows_store::StoredFlow;

use super::flow_start::{flow_of, publish, row_when, stored, write, FLOW, LIGHT};
use super::*;
use crate::structured::{record, starts, stdin_lines};
use crate::ws_default_models::starts::{Rig, PROJECT};

const WORKER: &str = ".micold/prompts/worker.md";
const TOOL: &str = ".micold/flow/steps/tool/tool.sh";
const SKILL: &str = ".claude/skills/house/SKILL.md";

/// A flow whose command, skill, rubric and worker text all say `word`, and which has a step for issues
/// with the label `docs`.
fn flow_that_says(word: &str) -> Vec<(&'static str, String)> {
    let tool = format!("echo \"tool: {word}\"\nenv | grep '^MICOLD_' | sort\n");
    vec![
        (
            FLOW,
            format!(
                "{LIGHT}[actions.check]\nreplace = {{ step = \"tool\" }}\n\
                 after = [{{ run = \"echo docs: {word}\", labels = [\"docs\"] }}]\n\
                 [actions.review]\nreplace = {{ step = \"look\" }}\n\
                 [actions.review-plan]\nskip = \"{word}\"\n"
            ),
        ),
        (
            ".micold/flow/steps/tool/step.toml",
            "kind = \"command\"\nrun = 'bash \"$MICOLD_FLOW_STEP/tool.sh\"'\n".to_owned(),
        ),
        (TOOL, tool),
        (
            ".micold/flow/steps/look/step.toml",
            "kind = \"review\"\nrubric = \"rubric.md\"\nharness.skills = [\"house\"]\n".to_owned(),
        ),
        (
            ".micold/flow/steps/look/rubric.md",
            format!("Look for {word}.\n"),
        ),
        (WORKER, format!("Write {word}.\n")),
        (
            SKILL,
            format!("---\nname: house\ndescription: The style.\n---\nPrefer {word}.\n"),
        ),
    ]
}

fn put(root: &Path, files: &[(&str, String)]) {
    let files: Vec<(&str, &str)> = files.iter().map(|(name, text)| (*name, &**text)).collect();
    write(root, &files);
}

/// All files below `dir`, by name.
fn files_in(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![dir.to_owned()];
    while let Some(at) = open.pop() {
        for entry in std::fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else {
                let name = path.strip_prefix(dir).unwrap().to_owned();
                found.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// What the stand-in `claude` was launched with in the folder `at`.
struct Launched {
    at: PathBuf,
    argv: String,
    env: BTreeMap<String, String>,
}

impl Launched {
    fn last_in(at: &Path) -> Self {
        let env = record(at, "env-record");
        let env = env.lines().filter_map(|line| line.split_once('='));
        Self {
            at: at.to_owned(),
            argv: record(at, "argv-record"),
            env: env.map(|(k, v)| (k.to_owned(), v.to_owned())).collect(),
        }
    }

    /// What stands after each `flag`, up to the next one.
    fn given(&self, flag: &str) -> Vec<String> {
        let flag = format!("{flag}\n");
        let parts = self.argv.split(&flag).skip(1);
        parts
            .map(|part| part.split("\n--").next().unwrap().trim_end().to_owned())
            .collect()
    }

    /// The folder of the frozen flow.
    fn frozen(&self) -> PathBuf {
        PathBuf::from(&self.env["MICOLD_FLOW_DIR"])
    }

    /// All that the worker has of its flow: its instructions, the arguments and the files.
    fn flow(&self) -> (Vec<Vec<String>>, BTreeMap<PathBuf, Vec<u8>>) {
        let [program, frozen] = &self.given("--plugin-dir")[..] else {
            panic!("the program and the flow: {}", self.argv);
        };
        assert!(Path::new(program).join("bin/micold-flow").is_file());
        assert_eq!(Path::new(frozen), self.frozen());
        let flags = ["--append-system-prompt", "--plugin-dir", "--agents"];
        let args = flags.map(|flag| self.given(flag)).into();
        (args, files_in(&self.frozen()))
    }

    /// The worker calls the runner; the first line of its answer and the others.
    fn asks(&self, args: &[&str]) -> (String, String) {
        let program = Path::new(&self.given("--plugin-dir")[0]).join("bin/micold-flow");
        let done = std::process::Command::new(program)
            .args(args)
            .current_dir(&self.at)
            .env_clear()
            .envs(&self.env)
            .output()
            .unwrap();
        let said = String::from_utf8(done.stdout).unwrap();
        let wrong = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{args:?}: {said}{wrong}");
        let (first, others) = said.split_once('\n').unwrap_or((&said, ""));
        (first.to_owned(), others.to_owned())
    }

    /// The worker does what the flow gives it from `from` on, until it has to wait: the name of each step
    /// and what a command printed.
    fn walks(&self, from: &[&str]) -> Vec<(String, String)> {
        self.asks(from);
        let mut did = Vec::new();
        loop {
            let (first, _) = self.asks(&["next"]);
            let Some((id, rest)) = first
                .strip_prefix("step ")
                .and_then(|step| step.split_once(" ("))
            else {
                assert!(first.starts_with("wait: "), "{first}");
                return did;
            };
            let (kind, name) = rest.split_once("): ").unwrap();
            let mut printed = String::new();
            match kind {
                "command" => printed = self.asks(&["run", id]).1,
                "review" => {
                    self.asks(&["begin", id]);
                    self.asks(&["verdict", id, "clean"]);
                }
                _ => {
                    self.asks(&["done", id]);
                }
            }
            did.push((name.to_owned(), printed));
            assert!(did.len() < 20, "{did:?}");
        }
    }
}

/// What the steps of `did` printed that say a word.
fn words(did: &[(String, String)]) -> Vec<&str> {
    let lines = did.iter().flat_map(|(_, printed)| printed.lines());
    lines
        .filter(|line| line.starts_with("tool: ") || line.starts_with("docs: "))
        .collect()
}

fn names(did: &[(String, String)]) -> Vec<&str> {
    did.iter().map(|(name, _)| &**name).collect()
}

impl Stand {
    /// A worker on a task for issue `number` or for none, at work by `flow`.
    async fn by_flow(
        &self,
        office: &Office,
        files: &[(&str, String)],
        number: Option<u64>,
    ) -> (WorkerRecord, StoredFlow) {
        publish(self.listener.hub.path(), "acme/a", |root| put(root, files));
        let mut args = json!({"project": A, "title": "one", "brief": "make it blue"});
        if let Some(number) = number {
            args["issue"] = json!({ "number": number });
        }
        let made = self.call(office, "enqueue_task", args).await.unwrap();
        self.works_on(office, made["id"].as_str().unwrap()).await
    }

    /// The coordinator starts `task`; its worker once it has read its brief.
    async fn works_on(&self, office: &Office, task: &str) -> (WorkerRecord, StoredFlow) {
        let known: BTreeSet<_> = self.workers().await.into_iter().map(|w| w.unit).collect();
        self.begins(office, task).await.unwrap();
        let is_new = |w: &WorkerRecord| w.briefed && !known.contains(&w.unit);
        until("it has its brief", async || {
            self.workers().await.iter().any(is_new)
        })
        .await;
        let row = self.workers().await.into_iter().find(is_new).unwrap();
        until("its turn ended", async || !self.in_turn(&row)).await;
        let session = self.session(&row).await;
        crate::ws_stateless_restart::leave_conversation(
            &self.worktree(&row),
            session.parse().unwrap(),
        );
        let flow = flow_of(self.dir(), task).await.unwrap();
        (row, flow)
    }

    /// The worker of `row` calls a tool.
    async fn worker_says(
        &self,
        row: &WorkerRecord,
        tool: &str,
        args: Value,
    ) -> Result<Value, CoordinatorCallError> {
        let session = self.session(row).await;
        let daemon = row.instance.as_ref().unwrap();
        self.call_from(daemon, &session, tool, args).await
    }

    /// The pod of `row` dies, `then` is done, and the next pod's daemon goes on with its session.
    async fn goes_on_in_a_new_pod(&self, row: &WorkerRecord, then: impl FnOnce()) {
        let at = self.worktree(row);
        let before = starts(&at);
        self.goes_away(row).await;
        then();
        self.listener.revive(row.instance.as_ref().unwrap()).await;
        until("its session is resumed", async || starts(&at) == before + 1).await;
    }

    /// The data directory of the daemon of `row`.
    fn data_of(&self, row: &WorkerRecord) -> PathBuf {
        let home = self.listener.home(row.instance.as_ref().unwrap());
        home.unwrap().join("data")
    }
}

/// US3.1 to US3.4, FR-015, FR-016, SC-003: the worker has the flow of its start and runs by it, whatever is
/// changed on its branch or merged meanwhile, over a new pod and a restart of the orchestrator; its place
/// in the flow is kept. The next task has what was merged.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_on_the_branch_or_merged_later_changes_the_flow_of_a_worker_that_runs() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, stored) = stand.by_flow(&office, &flow_that_says("first"), None).await;
    let at = stand.worktree(&row);
    let launched = Launched::last_in(&at);
    let (args, files) = launched.flow();
    let task = row.task.clone().unwrap();
    let folder = stand.data_of(&row).join("task-flows").join(&task);
    assert_eq!(launched.frozen(), folder.join(&stored.digest));
    let prompt = &args[0][0];
    assert!(prompt.contains("Write first."), "{prompt}");
    assert!(prompt.contains("bash \"$MICOLD_FLOW_STEP/tool.sh\"") || prompt.contains("tool"));
    let agents = &args[2][0];
    assert!(agents.contains("Look for first."), "{agents}");
    let has = |files: &BTreeMap<PathBuf, Vec<u8>>, text: &str| {
        files
            .values()
            .any(|f| String::from_utf8_lossy(f).contains(text))
    };
    assert!(has(&files, "Prefer first.") && has(&files, "tool: first"));
    let context = std::fs::read_to_string(&launched.env["MICOLD_FLOW_CONTEXT"]).unwrap();
    assert_eq!(context, stored.context);
    let did = launched.walks(&["at", "implement"]);
    assert_eq!(names(&did), ["build", "tool", "look", "open-pr"]);
    assert_eq!(words(&did), ["tool: first"]);

    // The worker changes all of it on its branch, and so does somebody on the default branch.
    put(&at, &flow_that_says("second"));
    git(&at, &["add", "-A"]);
    git(&at, &["commit", "-qm", "another flow"]);
    let merged = flow_that_says("third");
    publish(stand.listener.hub.path(), "acme/a", |root| {
        put(root, &merged)
    });
    let did = launched.walks(&["returned", "changes"]);
    assert_eq!(names(&did), ["on-changes", "tool", "look"]);
    assert_eq!(words(&did), ["tool: first"]);

    stand.goes_on_in_a_new_pod(&row, || {}).await;
    let again = Launched::last_in(&at);
    assert!(again.argv.contains("--resume"), "{}", again.argv);
    assert_eq!(again.flow(), (args.clone(), files.clone()));
    let launch = "MICOLD_FLOW_LAUNCH";
    assert_ne!(again.env[launch], launched.env[launch]);
    // The runner knows where the flow stands: the branch came back a second time.
    assert_eq!(
        again.asks(&["next"]).0,
        launched.asks(&["next"]).0,
        "its place is kept"
    );
    assert_eq!(words(&again.walks(&["returned", "red"])), ["tool: first"]);

    let stand = stand.restart().await;
    stand.goes_on_in_a_new_pod(&row, || {}).await;
    let last = Launched::last_in(&at);
    assert_eq!(last.flow(), (args, files));
    assert_eq!(
        words(&last.walks(&["returned", "conflict"])),
        ["tool: first"]
    );
    assert_eq!(flow_of(stand.dir(), &task).await, Some(stored));

    let (next, _) = stand.by_flow(&office, &merged, None).await;
    let next = Launched::last_in(&stand.worktree(&next));
    assert_eq!(words(&next.walks(&["at", "implement"])), ["tool: third"]);
}

/// FR-015: a daemon that lost the flow, or has it changed, starts no session without it. It gets the one
/// that was stored again when it links, and the session goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_the_flow_gets_it_again_before_the_session_goes_on() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, stored) = stand.by_flow(&office, &flow_that_says("first"), None).await;
    let before = Launched::last_in(&stand.worktree(&row)).flow();
    publish(stand.listener.hub.path(), "acme/a", |root| {
        put(root, &flow_that_says("second"))
    });
    let data = stand.data_of(&row);
    let bundle = data
        .join("task-flows")
        .join(row.task.as_ref().unwrap())
        .join(format!("{}.bundle.json", stored.digest));
    let kept = || {
        let bundle = std::fs::read_to_string(&bundle).unwrap();
        digest(&bundle, &stored.context)
    };
    assert_eq!(kept(), stored.digest);
    let lose = || std::fs::rename(data.join("task-flows"), data.join("lost")).unwrap();
    let change = || std::fs::write(&bundle, stored.bundle.replace("first", "other")).unwrap();
    let ways: [(&str, &(dyn Fn() + Sync)); 2] = [("lost", &lose), ("changed", &change)];
    for (what, away) in ways {
        stand.goes_on_in_a_new_pod(&row, away).await;
        assert_eq!(kept(), stored.digest, "{what}");
        let again = Launched::last_in(&stand.worktree(&row));
        assert_eq!(again.flow(), before, "{what}");
    }
}

/// US3.5, FR-004: a step for a label runs for an issue that had it at the start, whatever its labels are
/// later; and what a command of a step knows of the task.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_for_a_label_runs_for_a_task_whose_issue_had_it_at_the_start() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let files = flow_that_says("first");
    let github = &stand.listener.github;
    github.label("acme/a", 41, &["Docs"]);
    let (labelled, stored) = stand.by_flow(&office, &files, Some(41)).await;
    let at = stand.worktree(&labelled);
    let launched = Launched::last_in(&at);
    let did = launched.walks(&["at", "implement"]);
    assert_eq!(words(&did), ["tool: first", "docs: first"]);

    let printed = &did.iter().find(|(name, _)| name == "tool").unwrap().1;
    let seen: BTreeMap<&str, &str> = printed.lines().filter_map(|l| l.split_once('=')).collect();
    let head = git(&at, &["rev-parse", "HEAD"]);
    let task = labelled.task.clone().unwrap();
    for (name, value) in [
        ("MICOLD_FLOW_TASK", &*task),
        ("MICOLD_FLOW_ISSUE", "acme/a#41"),
        ("MICOLD_FLOW_COLUMN", "implement"),
        ("MICOLD_FLOW_HEAD", &head),
        ("MICOLD_FLOW_BASE", &head),
    ] {
        assert_eq!(seen.get(name), Some(&value), "{name}: {printed}");
    }
    let step = Path::new(seen["MICOLD_FLOW_STEP"]);
    assert!(step.starts_with(launched.frozen()), "{}", step.display());
    let worktrees: Value = serde_json::from_str(seen["MICOLD_FLOW_REPOS"]).unwrap();
    assert_eq!(
        worktrees,
        json!([{"label": "a", "path": at, "base": head, "head": head}])
    );
    for own in ["DIR", "CONTEXT", "JOURNAL", "LAUNCH"] {
        assert!(!seen.contains_key(&*format!("MICOLD_FLOW_{own}")), "{own}");
    }

    github.label("acme/a", 41, &[]);
    github.label("acme/a", 42, &["docs"]);
    stand.goes_on_in_a_new_pod(&labelled, || {}).await;
    let again = Launched::last_in(&at);
    let context = std::fs::read_to_string(&again.env["MICOLD_FLOW_CONTEXT"]).unwrap();
    assert_eq!(context, stored.context);
    let did = again.walks(&["returned", "changes"]);
    assert_eq!(words(&did), ["tool: first", "docs: first"]);

    let (other, _) = stand.by_flow(&office, &files, None).await;
    let other = Launched::last_in(&stand.worktree(&other));
    let did = other.walks(&["at", "implement"]);
    assert_eq!(words(&did), ["tool: first"]);
    let printed = &did.iter().find(|(name, _)| name == "tool").unwrap().1;
    assert!(printed.contains("MICOLD_FLOW_ISSUE=\n"), "{printed}");
}

/// Plan, *Design* 3: a worker whose daemon is of a release that runs no flows does not start. Its
/// coordinator reads the release that is needed.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_is_too_old_starts_no_worker_and_the_release_is_named() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let no_flows = &stand.listener.no_flows;
    no_flows.store(true, std::sync::atomic::Ordering::SeqCst);
    let task = stand.enqueue(&office, "one").await;
    stand.begins(&office, &task).await.unwrap();
    let failed = async || {
        let told = stand.told(&office).await.into_iter();
        let mut failed = told.filter(|(event, _)| event == "worker_start_failed");
        failed.next().map(|(_, body)| body)
    };
    until("the start failed", async || failed().await.is_some()).await;
    let cause = failed().await.unwrap()["cause"].to_string();
    let needed = format!("micold {} or later", env!("CARGO_PKG_VERSION"));
    assert!(cause.contains(&needed), "{cause}");
    assert!(stand.units().await.is_empty(), "no worker ran");
    stand.nothing_left(&office).await;

    // A worker on no task has no flow, and its daemon may be as old as it is.
    stand.worker(&office, "feat/one").await;
}

/// US7.4: another harness repository, chosen while a task runs, is for the next start; over a workspace of
/// two repositories, whose worktrees the runner is told.
#[tokio::test(flavor = "multi_thread")]
async fn another_harness_repository_leaves_a_running_worker_its_flow() {
    let mut rig = Rig::start().await;
    let repos = rig.s._dir.path().join("repos");
    fake_github::seed_repo(&repos, "max-speed/web");
    let says = |repo: &str, word: &str| {
        let files = flow_that_says(word);
        publish(&repos, repo, |root| put(root, &files));
    };
    says("max-speed/app", "first");
    says("max-speed/web", "second");
    let c = rig.coordinator("api", Value::Null).await;
    let url = "https://github.com/max-speed/web";
    let add = json!({"type":"add_project_repository","project":PROJECT,"url":url});
    let added = rig.ask(add).await;
    let projects = added["projects"].as_array().unwrap();
    let project = projects.iter().find(|p| p["identity"] == PROJECT).unwrap();
    let web = project["repositories"][1]["id"].clone();
    rig.ask(json!({"type":"add_project","daemon":"d1","url":url}))
        .await;
    // A clone has the default branch; this folder is no clone.
    let main = ["update-ref", "refs/remotes/origin/main", "HEAD"];
    git(rig.s.home.path(), &main);
    let task = json!({"project":PROJECT,"title":"one","brief":"go"});
    let task = rig.call(&c, "enqueue_task", task).await["id"].clone();
    rig.call(&c, "start_task", json!({ "task": task })).await;
    let stored = flow_of(rig.api.orchestrator.dir.path(), task.as_str().unwrap()).await;
    let digest = stored.unwrap().digest;

    let (session, root) = rig.workspace_session();
    let launched = Launched::last_in(&root);
    assert!(launched.frozen().ends_with(&digest));
    let before = launched.flow();
    // FR-017: the project's text comes from the harness repository, over a workspace of two as well.
    let prompt = &before.0[0][0];
    assert!(prompt.contains("Write first."), "{prompt}");
    let harness = json!({"type":"set_project_harness","project":PROJECT,"repository":web});
    rig.ask(harness).await;
    let ran = starts(&root);
    rig.ask(json!({"type":"restart_session","daemon":"d1","session":session}))
        .await;
    until("it is started again", async || starts(&root) == ran + 1).await;
    let again = Launched::last_in(&root);
    assert_eq!(again.flow(), before);
    let did = again.walks(&["at", "implement"]);
    assert_eq!(words(&did), ["tool: first"]);
    let printed = &did.iter().find(|(name, _)| name == "tool").unwrap().1;
    for label in ["app", "web"] {
        let said = format!("\"label\": \"{label}\"");
        assert!(printed.contains(&said), "{label}: {printed}");
    }
}

/// US2.12, FR-017, FR-018: the instructions and the first message together name each action once, in the
/// flow's table, and the program by its full path. A project's text comes behind them, or alone: then the
/// first message says how to plan, as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_is_told_each_action_once_and_the_projects_text_behind_it_or_alone() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let told = async |own: Option<&str>| {
        let mut files = vec![(FLOW, LIGHT.to_owned())];
        files.extend(own.map(|own| (WORKER, own.to_owned())));
        if own.is_some_and(|own| own.starts_with("<!--")) {
            files.remove(0);
        }
        let (row, _) = stand.by_flow(&office, &files, None).await;
        let at = stand.worktree(&row);
        let launched = Launched::last_in(&at);
        let program = Path::new(&launched.given("--plugin-dir")[0]).join("bin/micold-flow");
        let [prompt] = &launched.given("--append-system-prompt")[..] else {
            panic!("{}", launched.argv);
        };
        let first = stdin_lines(&at).join("\n");
        assert!(first.contains("make it blue"), "{first}");
        let task = row.task.clone().unwrap();
        (prompt.clone(), first, program.display().to_string(), task)
    };
    let of_the_flow = |prompt: &str, first: &str, program: &str| {
        let all = format!("{prompt}\n{first}");
        for action in [
            "ready",
            "write-plan",
            "build",
            "check",
            "review",
            "open-pr",
            "on-red",
        ] {
            let named = all.matches(&format!("`{action}`")).count();
            assert_eq!(named, 1, "{action}: {all}");
        }
        assert!(!all.contains("`hand-off`"), "{all}");
        assert!(prompt.contains(&format!("`{program} next`")), "{prompt}");
        assert!(prompt.contains("`report_not_ready("), "{prompt}");
        assert!(
            !first.contains("record_plan"),
            "the plan is an action: {first}"
        );
    };
    let (prompt, first, program, _) = told(None).await;
    of_the_flow(&prompt, &first, &program);
    let (added, first, program, task) = told(Some("Be brief in {{task}}.\n")).await;
    of_the_flow(&added, &first, &program);
    assert!(added.ends_with(&format!("Be brief in {task}.")), "{added}");
    let (alone, first, _, task) = told(Some("<!-- micold: replace -->\nOnly {{task}}.\n")).await;
    assert_eq!(alone, format!("Only {task}."));
    assert!(first.contains("record_plan"), "{first}");
}

/// What the worker says is missing, as its card and its coordinator read it.
const MISSING: [&str; 2] = ["acceptance lines", "a scope: which \"pages\""];

/// The events of `kind` that the coordinator has.
async fn events(dir: &Path, coordinator: &str, kind: &'static str) -> Vec<Value> {
    let id = coordinator.to_owned();
    let all = read(dir, move |db| {
        SqlMessageStore::new(db, TenantId::default())
            .list(&id)
            .unwrap()
    })
    .await;
    all.into_iter()
        .filter(|(m, _)| m.message.event_type.as_deref() == Some(kind))
        .map(|(m, _)| serde_json::from_str(&m.message.body).unwrap())
        .collect()
}

/// That `task` is back in TODO, without a worker, kept from a start of the runtime's own and from being
/// first, and with no attempt counted.
fn is_not_ready(task: &StoredTask) {
    let missing = MISSING.map(str::to_owned).to_vec();
    assert_eq!(task.phase_text(), "todo");
    assert_eq!(task.flow_refusal, Some(FlowRefusal::NotReady { missing }));
    assert_eq!((task.unit.as_ref(), task.attempt), (None, 1));
    assert!(task.held && task.first.is_none());
}

/// US1.2, US1.3, FR-013: what an issue lacks takes the task back to To do. Its worker is over and its pod
/// goes, the next task starts, and this one again once its coordinator starts it. A task without an issue
/// is ready with a brief that says what is to be done.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_is_not_ready_waits_in_to_do_for_its_coordinator() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let files = [(FLOW, LIGHT.to_owned())];
    let report = json!({ "missing": MISSING });
    let (ready, _) = stand.by_flow(&office, &files, None).await;
    let launched = Launched::last_in(&stand.worktree(&ready));
    assert_eq!(names(&launched.walks(&["next"])), ["ready", "write-plan"]);
    let plan = json!({"plan": "do it"});
    let planned = stand.worker_says(&ready, "record_plan", plan).await;
    assert_eq!(planned.unwrap()["phase"], "implement");
    let late = stand.worker_says(&ready, "report_not_ready", report.clone());
    assert_eq!(late.await.unwrap_err().code, "wrong_phase");

    // One place in Plan, so the next task waits for it.
    let mut ws = stand.api.client().await;
    let kanban = json!({"limits": {"plan": 1}, "rules": {"auto_start": true}});
    let saved = ws
        .ask(json!({"id":1,"type":"update_project","project":A,"patch":{"kanban":kanban}}))
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    ws.ask(json!({"id": 2, "type": "subscribe"})).await;
    let (row, before) = stand.by_flow(&office, &files, Some(41)).await;
    let task = row.task.clone().unwrap();
    let next = stand.enqueue(&office, "next").await;
    stand.passes(10).await;
    assert_eq!(stand.task(&office, &next).await["phase"], "todo");
    let first = json!({"task": task, "hold": []});
    stand.call(&office, "run_task_first", first).await.unwrap();

    let launched = Launched::last_in(&stand.worktree(&row));
    let (first, _) = launched.asks(&["next"]);
    assert!(first.starts_with("step ready/1 "), "{first}");
    let (said, _) = launched.asks(&["failed", "ready/1", "no acceptance lines"]);
    assert_eq!(said, "wait: report that the task is not ready");
    let answer = stand.worker_says(&row, "report_not_ready", report.clone());
    let answer = answer.await.unwrap();
    assert_eq!(
        (&answer["task"], &answer["phase"]),
        (&json!(task), &json!("todo"))
    );
    is_not_ready(&stored(stand.dir(), &task).await);
    let units = stand.units().await;
    let unit = units
        .iter()
        .find(|u| u.record.id.as_str() == row.unit)
        .unwrap();
    assert_eq!(unit.record.state, UnitState::Done);
    let shown = row_when(&mut ws, &task, |row| {
        row["flow_refusal"]["kind"] == "not_ready"
    })
    .await;
    assert_eq!(shown["flow_refusal"]["missing"], json!(MISSING));
    let told = async || events(stand.dir(), &office.coordinator, "not_ready").await;
    let of_it = told().await;
    assert_eq!(of_it.len(), 1, "{of_it:?}");
    assert_eq!(
        (&of_it[0]["task"], &of_it[0]["missing"]),
        (&json!(task), &json!(MISSING))
    );

    // The next one starts, and this one does not by itself.
    until("the next task starts", async || {
        stand.passes(10).await;
        stand.task(&office, &next).await["phase"] != "todo"
    })
    .await;
    until("its pod is gone", async || {
        stand.workers().await.iter().all(|w| w.unit != row.unit)
    })
    .await;
    stand.passes(10).await;
    is_not_ready(&stored(stand.dir(), &task).await);
    assert_eq!(told().await.len(), 1);

    // Its coordinator starts it: another start, which begins at the first action.
    let kanban = json!({"limits": {"plan": 3}, "rules": {"auto_start": true}});
    ws.ask(json!({"id":3,"type":"update_project","project":A,"patch":{"kanban":kanban}}))
        .await;
    let (again, flow) = stand.works_on(&office, &task).await;
    assert_ne!((&again.unit, &flow.digest), (&row.unit, &before.digest));
    let of_task = stored(stand.dir(), &task).await;
    assert_eq!(
        (of_task.flow_refusal, of_task.held, of_task.attempt),
        (None, false, 1)
    );
    let launched = Launched::last_in(&stand.worktree(&again));
    let (first, _) = launched.asks(&["next"]);
    assert!(first.starts_with("step ready/1 "), "{first}");
}

/// FR-013 on a machine, where the worktree of the start that was not ready stays: the next start has a
/// branch of its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_was_not_ready_starts_again_on_a_machine() {
    let mut rig = Rig::start().await;
    let c = rig.coordinator("api", Value::Null).await;
    let task = json!({"project":PROJECT,"title":"one","brief":"go"});
    let task = rig.call(&c, "enqueue_task", task).await["id"].clone();
    let id = task.as_str().unwrap();
    let start = json!({ "task": task });
    rig.call(&c, "start_task", start.clone()).await;
    let dir = rig.api.orchestrator.dir.path().to_owned();
    let units = async || {
        read(&dir, |db| {
            SqlUnitStore::new(db, TenantId::default()).units().unwrap()
        })
        .await
    };
    let first = units().await.pop().unwrap();
    let session = first.session_id.clone().unwrap();
    let report = json!({ "missing": MISSING });
    let said = rig.once_from(&session, "report_not_ready", report).await;
    assert_eq!(said.unwrap()["phase"], "todo");
    is_not_ready(&stored(&dir, id).await);

    rig.call(&c, "start_task", start).await;
    let all = units().await;
    let again = all.iter().find(|u| u.record.id != first.record.id).unwrap();
    assert_eq!(again.record.state, UnitState::Running);
    let of_task = stored(&dir, id).await;
    assert_eq!(of_task.unit.as_deref(), Some(again.record.id.as_str()));
    let (old, new) = (
        rig.folder(&task_branch(id)),
        rig.folder(&again.record.worktree),
    );
    assert_ne!(old, new);
    let (first, _) = Launched::last_in(&new).asks(&["next"]);
    assert!(first.starts_with("step ready/1 "), "{first}");
}

/// FR-018: what a worker by the flow is told of a task that came back sends it to the program, and its
/// own report that the plan does not hold is no second return: its new plan stands. One whose project
/// replaced the instructions is told what to do, as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_reported_its_plan_invalid_keeps_its_place_when_it_reads_of_it() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let plan = json!({"plan": "do it"});
    let invalid = json!({"reason": "no such API"});
    let returned = async |row: &WorkerRecord| {
        let inbox = stand.worker_says(row, "read_inbox", json!({})).await;
        let inbox = inbox.unwrap()["events"].clone();
        let mut events = inbox.as_array().unwrap().iter();
        let of_it = events.find(|m| m["type"] == "returned");
        let body = of_it.unwrap_or_else(|| panic!("{inbox}"))["body"].clone();
        serde_json::from_str::<Value>(body.as_str().unwrap()).unwrap()
    };
    let files = [(FLOW, LIGHT.to_owned())];
    let (row, _) = stand.by_flow(&office, &files, None).await;
    let launched = Launched::last_in(&stand.worktree(&row));
    let says = |tool, args| stand.worker_says(&row, tool, args);
    launched.walks(&["next"]);
    says("record_plan", plan.clone()).await.unwrap();
    assert!(launched.asks(&["at", "implement"]).0.starts_with("at: "));
    let back = says("report_plan_invalid", invalid.clone()).await;
    assert_eq!(back.unwrap()["phase"], "plan");
    assert_eq!(names(&launched.walks(&["at", "plan"])), ["write-plan"]);
    let planned = says("record_plan", plan.clone()).await;
    assert_eq!(planned.unwrap()["phase"], "implement");
    launched.asks(&["at", "implement"]);
    let told = returned(&row).await;
    assert_eq!(
        (&told["cause"], &told["reason"]),
        (&json!("plan_invalid"), &invalid["reason"])
    );
    let next = told["next"].as_str().unwrap();
    assert!(next.contains("only acknowledge this"), "{next}");
    assert!(
        next.contains("micold-flow") && !next.contains("record_plan"),
        "{next}"
    );
    let (first, _) = launched.asks(&["next"]);
    assert!(first.starts_with("step build/1 "), "{first}");

    let own = "<!-- micold: replace -->\nOnly this.\n".to_owned();
    let (row, _) = stand.by_flow(&office, &[(WORKER, own)], None).await;
    for (tool, args) in [("record_plan", plan), ("report_plan_invalid", invalid)] {
        stand.worker_says(&row, tool, args).await.unwrap();
    }
    let next = returned(&row).await["next"].clone();
    assert_eq!(
        next,
        "read the reason, then call record_plan with a new plan"
    );
}
