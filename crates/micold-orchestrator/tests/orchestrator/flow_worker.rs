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

pub(super) const WORKER: &str = ".micold/prompts/worker.md";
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

pub(super) fn put(root: &Path, files: &[(&str, String)]) {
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

/// The worker commits `text` as the file `name`.
pub(super) fn commits(at: &Path, name: &str, text: &str) {
    let file = at.join(name);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
    git(at, &["add", "-A"]);
    git(at, &["commit", "-qm", name]);
}

/// What the stand-in `claude` was launched with in the folder `at`.
pub(super) struct Launched {
    at: PathBuf,
    argv: String,
    env: BTreeMap<String, String>,
}

impl Launched {
    pub(super) fn last_in(at: &Path) -> Self {
        let env = record(at, "env-record");
        let env = env.lines().filter_map(|line| line.split_once('='));
        Self {
            at: at.to_owned(),
            argv: record(at, "argv-record"),
            env: env.map(|(k, v)| (k.to_owned(), v.to_owned())).collect(),
        }
    }

    /// What stands after each `flag`, up to the next one.
    pub(super) fn given(&self, flag: &str) -> Vec<String> {
        let flag = format!("{flag}\n");
        let parts = self.argv.split(&flag).skip(1);
        parts
            .map(|part| part.split("\n--").next().unwrap().trim_end().to_owned())
            .collect()
    }

    /// Puts `folder` before all else in the `PATH` of the worker: what stands there is run by its steps.
    pub(super) fn finds_first(&mut self, folder: &Path) {
        let path = self.env["PATH"].clone();
        self.env
            .insert("PATH".to_owned(), format!("{}:{path}", folder.display()));
    }

    pub(super) fn variable(&self, name: &str) -> &str {
        &self.env[name]
    }

    pub(super) fn program(&self) -> PathBuf {
        Path::new(&self.given("--plugin-dir")[0]).join("bin/micold-flow")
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

    /// The worker calls the runner: the code that it ends with, and its answer.
    pub(super) fn calls(&self, args: &[&str]) -> (Option<i32>, String) {
        let done = std::process::Command::new(self.program())
            .args(args)
            .current_dir(&self.at)
            .env_clear()
            .envs(&self.env)
            .output()
            .unwrap();
        let wrong = String::from_utf8_lossy(&done.stderr);
        let said = String::from_utf8(done.stdout).unwrap() + &wrong;
        (done.status.code(), said)
    }

    /// The worker calls the runner; the first line of its answer and the others.
    pub(super) fn asks(&self, args: &[&str]) -> (String, String) {
        let (code, said) = self.calls(args);
        assert_eq!(code, Some(0), "{args:?}: {said}");
        let (first, others) = said.split_once('\n').unwrap_or((&said, ""));
        (first.to_owned(), others.to_owned())
    }

    /// The step that is next: its id, and how it is done.
    pub(super) fn step(&self) -> (String, String) {
        let (first, how) = self.asks(&["next"]);
        let id = first
            .strip_prefix("step ")
            .and_then(|s| s.split(' ').next());
        (id.unwrap_or_else(|| panic!("{first}")).to_owned(), how)
    }

    /// The names of the steps as `micold-flow show` lists those of the project in `root`, up to the first
    /// report of the pull request.
    fn shown(&self, root: &Path) -> Vec<String> {
        let root = root.to_str().unwrap();
        let (shown, _) = self.asks(&["show", "--json", "--root", root]);
        let shown: Value = serde_json::from_str(&shown).unwrap();
        let actions = shown["actions"].as_array().unwrap().iter();
        let first = actions.take_while(|a| a["action"] != "on-red");
        let steps = first.flat_map(|a| a["steps"].as_array().unwrap());
        steps
            .map(|s| s["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The step `id` passes; what a command printed.
    pub(super) fn does(&self, id: &str, kind: &str) -> String {
        match kind {
            "command" => return self.asks(&["run", id]).1,
            "review" => {
                self.asks(&["begin", id]);
                self.asks(&["verdict", id, "clean"]);
            }
            _ => {
                self.asks(&["done", id]);
            }
        }
        String::new()
    }

    /// The worker does what the flow gives it until the step `stop`, by its id or name, is next, which it
    /// leaves: the id.
    pub(super) fn walks_to(&self, stop: &str) -> String {
        self.walks_to_doing(stop, |_| ()).0
    }

    /// [`Self::walks_to`], with the work of each step done by `work` before the step ends: the id, and the names
    /// of the steps that passed on the way.
    pub(super) fn walks_to_doing(
        &self,
        stop: &str,
        mut work: impl FnMut(&str),
    ) -> (String, Vec<String>) {
        let mut did = Vec::new();
        for _ in 0..20 {
            let (first, _) = self.asks(&["next"]);
            let step = first.strip_prefix("step ").and_then(|s| s.split_once(" ("));
            let (id, rest) = step.unwrap_or_else(|| panic!("before {stop}: {first}"));
            let (kind, name) = rest.split_once("): ").unwrap();
            if id == stop || name == stop {
                return (id.to_owned(), did);
            }
            work(name);
            self.does(id, kind);
            did.push(name.to_owned());
        }
        panic!("{stop} does not come");
    }

    /// The worker does what the flow gives it from `from` on, until it has to wait: the name of each step
    /// and what a command printed.
    pub(super) fn walks(&self, from: &[&str]) -> Vec<(String, String)> {
        self.walks_doing(from, |_| ())
    }

    /// [`Self::walks`], with the work of each step done by `work` before the step ends.
    pub(super) fn walks_doing(
        &self,
        from: &[&str],
        mut work: impl FnMut(&str),
    ) -> Vec<(String, String)> {
        self.asks(from);
        let mut did = Vec::new();
        loop {
            let (first, _) = self.asks(&["next"]);
            let Some((id, rest)) = first
                .strip_prefix("step ")
                .and_then(|step| step.split_once(" ("))
            else {
                let ends = ["wait: ", "action done: "].iter();
                assert!(
                    ends.into_iter().any(|end| first.starts_with(end)),
                    "{first}"
                );
                return did;
            };
            let (kind, name) = rest.split_once("): ").unwrap();
            work(name);
            did.push((name.to_owned(), self.does(id, kind)));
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

pub(super) fn names(did: &[(String, String)]) -> Vec<&str> {
    did.iter().map(|(name, _)| &**name).collect()
}

impl Stand {
    /// A worker on a task for issue `number` or for none, at work by the flow of `files`. Its worktree has none
    /// of them: it is a clone of another repository than the one that the start reads.
    pub(super) async fn by_flow(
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
    pub(super) async fn works_on(&self, office: &Office, task: &str) -> (WorkerRecord, StoredFlow) {
        let known: BTreeSet<_> = self.workers().await.into_iter().map(|w| w.unit).collect();
        self.begins(office, task).await.unwrap();
        self.is_at_work(task, &known).await
    }

    /// The worker of `task` that is none of `known`, once it has read its brief.
    pub(super) async fn is_at_work(
        &self,
        task: &str,
        known: &BTreeSet<String>,
    ) -> (WorkerRecord, StoredFlow) {
        let is_new = |w: &WorkerRecord| {
            w.briefed && w.task.as_deref() == Some(task) && !known.contains(&w.unit)
        };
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
    pub(super) async fn worker_says(
        &self,
        row: &WorkerRecord,
        tool: &str,
        args: Value,
    ) -> Result<Value, CoordinatorCallError> {
        let session = self.session(row).await;
        let daemon = row.instance.as_ref().unwrap();
        self.call_from(daemon, &session, tool, args).await
    }

    /// What the worker of `row` reads of its task that came back to it. It acknowledges it.
    pub(super) async fn returned(&self, row: &WorkerRecord) -> Value {
        let mut found = None;
        within("its task comes back", async {
            while found.is_none() {
                let inbox = self.worker_says(row, "read_inbox", json!({})).await;
                let inbox = inbox.unwrap()["events"].clone();
                let mut events = inbox.as_array().unwrap().iter();
                found = events.find(|m| m["type"] == "returned").cloned();
                tokio::time::sleep(LOOK).await;
            }
        })
        .await;
        let found = found.unwrap();
        let read = json!({ "ack": [found["id"]] });
        self.worker_says(row, "read_inbox", read).await.unwrap();
        serde_json::from_str(found["body"].as_str().unwrap()).unwrap()
    }

    /// The worker of `row` pushes its commit and reports pull request `number`, which reads as `state` says.
    pub(super) async fn reports(&self, row: &WorkerRecord, number: u64, state: Value) {
        let at = self.worktree(row);
        self.push(&at);
        let mut script = json!({"repo": "acme/a", "number": number});
        script["head"] = json!(git(&at, &["rev-parse", "HEAD"]));
        for (name, value) in state.as_object().unwrap() {
            script[name] = value.clone();
        }
        self.listener.github.pull("acme/a", number, script);
        let report = json!({ "number": number });
        self.worker_says(row, "report_pr", report).await.unwrap();
    }

    /// The owner approves pull request `number` of `row`'s task, and the runtime merges it.
    pub(super) async fn is_merged(&self, office: &Office, row: &WorkerRecord, number: u64) {
        let task = row.task.as_ref().unwrap();
        until("it waits for the owner", async || {
            self.task(office, task).await["phase"] == "review_ship"
        })
        .await;
        let mut ws = self.api.client().await;
        let board = ws.ask(json!({"id": 1, "type": "subscribe"})).await;
        let prs = board["snapshot"]["prs"].as_array().unwrap().iter();
        let pr = prs.clone().find(|p| p["number"] == number).unwrap();
        // Its pod may be given back by now, and its worktree with it.
        let head = &pr["head_full"];
        let approve = json!({"id": 2, "type": "decide_task", "task": task, "decision": "approve",
            "heads": [{"repository": pr["repository"], "number": number, "head": head}]});
        let said = ws.ask(approve).await;
        assert_ne!(said["type"], "error", "{said}");
        until("it is merged", async || {
            self.task(office, task).await["phase"] == "handoff"
        })
        .await;
        let merge = format!("/repos/acme/a/pulls/{number}/merge");
        let merged = self.listener.github.requests().into_iter();
        let merged = merged.filter(|r| r.method == "PUT" && r.path == merge);
        assert_eq!(merged.count(), 1, "{merge}");
    }

    /// The pod of `row` dies, `then` is done, and the next pod's daemon goes on with its session.
    pub(super) async fn goes_on_in_a_new_pod(&self, row: &WorkerRecord, then: impl FnOnce()) {
        let at = self.worktree(row);
        let before = starts(&at);
        self.goes_away(row).await;
        then();
        self.listener.revive(row.instance.as_ref().unwrap()).await;
        until("its session is resumed", async || starts(&at) == before + 1).await;
    }

    /// The data directory of the daemon of `row`.
    pub(super) fn data_of(&self, row: &WorkerRecord) -> PathBuf {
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
            "hand-off",
        ] {
            let named = all.matches(&format!("`{action}`")).count();
            assert_eq!(named, 1, "{action}: {all}");
        }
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
pub(super) async fn events(dir: &Path, coordinator: &str, kind: &'static str) -> Vec<Value> {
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

    // One place in Plan, so the next task waits for it. Auto-start comes on after this task's start
    // by hand, which a look of the runtime would else be first to make.
    let mut ws = stand.api.client().await;
    let kanban = json!({"limits": {"plan": 1}});
    let saved = ws
        .ask(json!({"id":1,"type":"update_project","project":A,"patch":{"kanban":kanban}}))
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    ws.ask(json!({"id": 2, "type": "subscribe"})).await;
    let (row, before) = stand.by_flow(&office, &files, Some(41)).await;
    let task = row.task.clone().unwrap();
    let next = stand.enqueue(&office, "next").await;
    let kanban = json!({"limits": {"plan": 1}, "rules": {"auto_start": true}});
    let saved = ws
        .ask(json!({"id":3,"type":"update_project","project":A,"patch":{"kanban":kanban}}))
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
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

    // Its coordinator starts it: another start, which begins at the first action. Auto-start goes off
    // first: a start lifts the hold before it claims the task, and a look in between would claim it.
    let kanban = json!({"limits": {"plan": 3}, "rules": {"auto_start": false}});
    ws.ask(json!({"id":4,"type":"update_project","project":A,"patch":{"kanban":kanban}}))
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
    let told = stand.returned(&row).await;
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
    let next = stand.returned(&row).await["next"].clone();
    assert_eq!(
        next,
        "read the reason, then call record_plan with a new plan"
    );
}

/// Adds what a run did to the steps so far; a step that ran again at once is one.
fn then(so_far: &mut Vec<String>, did: &[(String, String)]) {
    so_far.extend(did.iter().map(|(name, _)| name.clone()));
    so_far.dedup();
}

/// US1.1, US1.4, US1.5, US1.6, SC-001: a project in another language than Micold's, without any file for
/// it, goes from its issue to the merged pull request by the light preset, in the order in which `show`
/// prints it. The check that it does not name is told in the report, a fresh reviewer reads what the worker
/// corrected, and each reason for which the task comes back has its action.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_without_files_goes_from_its_issue_to_the_merge_by_the_preset() {
    const PULL: u64 = 660;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let files = [
        ("README.md", "# Count words\n".to_owned()),
        ("wordcount.py", "print(0)\n".to_owned()),
    ];
    let (row, flow) = stand.by_flow(&office, &files, Some(PULL + 1)).await;
    assert!(flow.context.contains("acme/a"), "{}", flow.context);
    let at = stand.worktree(&row);
    let launched = Launched::last_in(&at);
    assert!(launched.given("--agents")[0].contains("You did not write this change."));

    let mut did = Vec::new();
    then(&mut did, &launched.walks(&["next"]));
    let plan = json!({"plan": "count the words of a file"});
    let planned = stand.worker_says(&row, "record_plan", plan).await;
    assert_eq!(planned.unwrap()["phase"], "implement");
    launched.asks(&["at", "implement"]);
    let (build, how) = launched.step();
    assert_eq!(build, "build/1");
    assert!(how.contains("instructions.md"), "{how}");
    commits(&at, "wordcount.py", "print(1)\n");
    launched.asks(&["done", &build]);
    did.push("build".into());

    // The project names no check, so the review is next. It finds a fault.
    let (review, how) = launched.step();
    assert_eq!(review, "review/1");
    let first = git(&at, &["rev-parse", "HEAD"]);
    assert!(how.contains("anew") && how.contains(&first), "{how}");
    launched.asks(&["begin", &review]);
    let (said, left) = launched.asks(&["verdict", &review, "changes"]);
    assert_eq!(said, "failed: review/1");
    assert!(left.contains("2 of 3 attempts left"), "{left}");
    commits(&at, "wordcount.py", "print(2)\n");
    let (again, how) = launched.step();
    let second = git(&at, &["rev-parse", "HEAD"]);
    assert_eq!(again, review);
    assert!(how.contains("anew") && how.contains(&second), "{how}");
    then(&mut did, &launched.walks(&["next"]));
    assert_eq!(did, launched.shown(&at));
    assert_eq!(did, ["ready", "write-plan", "build", "review", "open-pr"]);
    let report = || {
        let (first, others) = launched.asks(&["report"]);
        format!("{first}\n{others}")
    };
    let said = report();
    for line in [
        "- check: nothing to do, the project names no step".to_owned(),
        format!("- review/1 review: passed for {}", &second[..12]),
    ] {
        assert!(said.lines().any(|l| l == line), "{line}: {said}");
    }

    let review = json!([{"id": "r1", "state": "CHANGES_REQUESTED", "author": {"login": "ada"},
        "url": "https://github.com/acme/a/pull/660#r1", "submittedAt": "2026-01-01T00:00:00Z"}]);
    let red = json!([{"name": "test", "conclusion": "FAILURE"}]);
    for (state, cause, reason, action) in [
        (json!({ "checks": red }), "checks_failed", "red", "on-red"),
        (
            json!({"review": "CHANGES_REQUESTED", "reviews": review}),
            "changes_requested",
            "changes",
            "on-changes",
        ),
        (
            json!({"mergeable": "CONFLICTING"}),
            "conflict",
            "conflict",
            "on-conflict",
        ),
    ] {
        stand.reports(&row, PULL, state).await;
        let told = stand.returned(&row).await;
        assert_eq!(told["cause"], cause, "{told}");
        let task = stand.task(&office, row.task.as_ref().unwrap()).await;
        assert_eq!(task["phase"], "implement", "{cause}");
        launched.asks(&["returned", reason]);
        let (step, _) = launched.step();
        assert_eq!(step, format!("{action}/1"));
        commits(&at, "wordcount.py", &format!("print({reason:?})\n"));
        assert_eq!(names(&launched.walks(&["next"])), [action, "review"]);
        let head = git(&at, &["rev-parse", "HEAD"]);
        let passed = format!("- review/1 review: passed for {}", &head[..12]);
        assert!(report().contains(&passed), "{cause}: {}", report());
    }
    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    stand.reports(&row, PULL, green).await;
    stand.is_merged(&office, &row, PULL).await;
    stand.hands_off(&row).await;
    stand.nothing_left(&office).await;
}

/// US2.1 to US2.5, SC-002: the next task of the project that wrote a command for the check, a reviewer of
/// its own and a step after the review runs those in the order of its files, and nothing of the preset in
/// their place. The reviewer is the agent that the files describe. A check that fails runs again once the
/// worker corrected the cause; one that cannot run asks the coordinator.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_with_its_own_steps_runs_them_in_the_order_of_its_files() {
    const RUBRIC: &str = "Count the words of the README yourself, then compare.\n";
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let own = "[actions.check]\nreplace = { run = \"sh test.sh\" }\n[actions.review]\n\
               replace = { step = \"count\" }\nafter = [{ run = \"echo licences are fine\" }, { run = \"echo docs\", labels = [\"docs\"] }]\n";
    let step =
        "kind = \"review\"\nrubric = \"rubric.md\"\n[harness]\nmodel = \"claude-haiku-4-5\"\n\
                effort = \"low\"\ntools = [\"Read\", \"Bash(wc:*)\"]\n";
    let files = [
        ("wordcount.py", "print(0)\n".to_owned()),
        ("test.sh", "cat said\nexit \"$(cat code)\"\n".to_owned()),
        ("said", "1 of 3 tests failed\n".to_owned()),
        ("code", "1\n".to_owned()),
        (FLOW, format!("{LIGHT}{own}")),
        (".micold/flow/steps/count/step.toml", step.to_owned()),
        (".micold/flow/steps/count/rubric.md", RUBRIC.to_owned()),
    ];
    let (row, _) = stand.by_flow(&office, &files, None).await;
    let at = stand.worktree(&row);
    let launched = Launched::last_in(&at);

    put(&at, &files);
    git(&at, &["add", "-A"]);
    git(&at, &["commit", "-qm", "the project"]);

    let mut did = Vec::new();
    then(&mut did, &launched.walks(&["next"]));
    let plan = json!({"plan": "count the words of a file"});
    stand.worker_says(&row, "record_plan", plan).await.unwrap();
    launched.asks(&["at", "implement"]);
    let (build, _) = launched.step();
    commits(&at, "wordcount.py", "print(1)\n");
    launched.asks(&["done", &build]);
    did.push("build".into());

    let (check, _) = launched.step();
    let (code, said) = launched.calls(&["run", &check]);
    assert_eq!((&*check, code), ("check/1", Some(1)), "{said}");
    for part in [
        "failed: check/1",
        "2 of 3 attempts left",
        "1 of 3 tests failed",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    commits(&at, "said", "python3 is not installed\n");
    commits(&at, "code", "2\n");
    assert_eq!(launched.step().0, check);
    let (code, asked) = launched.calls(&["run", &check]);
    assert_ne!(code, Some(0), "{asked}");
    assert!(asked.starts_with("stop: ask your coordinator\n"), "{asked}");
    assert_eq!(launched.calls(&["next"]).1, asked, "it goes no further");
    let ask = json!({"subject": "The check cannot run", "body": asked, "request_id": "q1"});
    let said = stand.worker_says(&row, "ask_coordinator", ask).await;
    said.unwrap();
    let inbox = stand.call(&office, "read_inbox", json!({})).await.unwrap();
    for part in ["check/1 (sh test.sh)", "python3 is not installed"] {
        assert!(inbox.to_string().contains(part), "{part}: {inbox}");
    }
    let answer = json!({"request_id": "q1", "text": "Use the one in tools."});
    let answered = stand.call(&office, "answer_question", answer).await;
    answered.unwrap();
    launched.asks(&["answered"]);
    commits(&at, "said", "3 tests passed\n");
    commits(&at, "code", "0\n");

    let last = launched.walks(&["next"]);
    assert!(last[0].1.contains("3 tests passed"), "{last:?}");
    then(&mut did, &last);
    let mut shown = launched.shown(&at);
    // The task has no issue, and so no label.
    shown.retain(|name| name != "echo docs");
    assert_eq!(did, shown);
    let (_, report) = launched.asks(&["report"]);
    let left_out = "- review/3 echo docs: did not apply, the issue has none of the labels docs";
    assert!(report.lines().any(|l| l == left_out), "{report}");
    assert_eq!(
        did[2..],
        [
            "build",
            "sh test.sh",
            "count",
            "echo licences are fine",
            "open-pr"
        ]
    );

    let agents: Value = serde_json::from_str(&launched.given("--agents")[0]).unwrap();
    let agents: Vec<&Value> = agents.as_object().unwrap().values().collect();
    let [reviewer] = agents[..] else {
        panic!("the default reviewer is not there: {agents:?}")
    };
    let mut reviewer = reviewer.clone();
    reviewer.as_object_mut().unwrap().remove("description");
    let of_the_files = json!({"prompt": RUBRIC, "model": "claude-haiku-4-5", "effort": "low",
        "tools": ["Read", "Bash(wc:*)"]});
    assert_eq!(reviewer, of_the_files);
}
