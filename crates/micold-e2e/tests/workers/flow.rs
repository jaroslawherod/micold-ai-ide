//! F1, the flow of a project on kind (#3060, specs/3060-project-flows/quickstart.md B2): the pinned CLI in a worker's own pod works by
//! it, from the issue to the merged pull request and the closed issue. The model is a script, `flow/rules.json`, which the fake GitHub answers by
//! ([`micold_e2e::trackers::fake_github`], `/__model`): it calls the program with the answers of the program before, as a worker does.
//! `flow/project` is the project, which names that model in its `.claude/settings.json` and lets its tools run unasked: no
//! person is here, and the CLI's own check of a tool call needs the real API.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::on_daemon;
use micold_e2e::trackers::gh::reaches_the_fake;
use serde_json::{json, Value};

use crate::crew::{kubectl, Crew, TOKEN};
use crate::rig::{decide, merges, Reviewed, REPO};
use crate::rows::{RELEASED, STARTS};
use crate::support::{claude_sessions_lock, ok, Api};

/// The issue of the task, and the pull request that `flow/rules.json` reports.
const ISSUE: u64 = 3_059;
const PULL: u64 = 3_060;
/// What the first rule answers.
const BRIEF: &str = "Count the words of a file.";
/// The acceptance lines of the issue: the hand-off answers each in its comment.
const ACCEPTANCE: [&str; 2] = [
    "Words are counted at any white space",
    "The licences are listed",
];
/// How the comment with the plan of a task begins (#2814 FR-022).
const PLAN: &str = "<!-- micold-plan:";
/// How long the worker may take from its brief until its pull request waits for the owner: some twenty calls of a tool.
const WORKS: Duration = Duration::from_secs(300);
/// A project in another language than Micold's, with a check, a reviewer and one more step of its own.
const PROJECT: [(&str, &str); 7] = [
    ("README.md", include_str!("flow/project/README.md")),
    ("wordcount.py", include_str!("flow/project/wordcount.py")),
    ("test.sh", include_str!("flow/project/test.sh")),
    (
        ".claude/settings.json",
        include_str!("flow/project/.claude/settings.json"),
    ),
    (
        ".micold/flow/flow.toml",
        include_str!("flow/project/.micold/flow/flow.toml"),
    ),
    (
        ".micold/flow/steps/count/step.toml",
        include_str!("flow/project/.micold/flow/steps/count/step.toml"),
    ),
    (
        ".micold/flow/steps/count/rubric.md",
        include_str!("flow/project/.micold/flow/steps/count/rubric.md"),
    ),
];

/// The default branch of the project's repository, which gets its old files back when the test ends.
struct DefaultBranch<'a> {
    api: &'a Api,
    clone: tempfile::TempDir,
    before: String,
}

impl<'a> DefaultBranch<'a> {
    fn of(api: &'a Api) -> Self {
        let clone = tempfile::tempdir().expect("a directory");
        let mut this = Self {
            api,
            clone,
            before: String::new(),
        };
        this.git(&["init", "-q"]);
        this.over_the_fake(&["fetch", "-q"], "main")
            .expect("the default branch");
        this.git(&["checkout", "-q", "FETCH_HEAD"]);
        this.before = this.git(&["rev-parse", "HEAD^{tree}"]);
        this
    }

    fn git(&self, args: &[&str]) -> String {
        self.try_git(args).unwrap_or_else(|wrong| panic!("{wrong}"))
    }

    fn try_git(&self, args: &[&str]) -> Result<String, String> {
        let done = Command::new("git")
            .arg("-C")
            .arg(self.clone.path())
            .args([
                "-c",
                "user.name=e2e",
                "-c",
                "user.email=e2e@example.invalid",
            ])
            .args(["-c", "http.proxy="])
            .args(args)
            .output()
            .map_err(|wrong| wrong.to_string())?;
        if !done.status.success() {
            let wrong = String::from_utf8_lossy(&done.stderr);
            return Err(format!("git {}: {wrong}", args[0]));
        }
        Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned())
    }

    /// `command` with the repository on the fake GitHub and `what`.
    fn over_the_fake(&self, command: &[&str], what: &str) -> Result<String, String> {
        let forward = self.api.fake();
        let url = format!("http://x-access-token:{TOKEN}@{}/{REPO}.git", forward.addr);
        self.try_git(&[command, &[&url, what]].concat())
    }

    /// The branch that a worker pushed last, and its commit.
    fn pushed(&self) -> (String, String) {
        let pushes = self.api.fake_control("/__pushes", None);
        let pushes = pushes.as_array().expect("pushes").iter().rev();
        let mut of_workers = pushes.filter(|p| p["ref"] != "refs/heads/main");
        let last = of_workers.next().expect("the worker's push");
        let text = |key: &str| last[key].as_str().expect("a text").to_owned();
        (text("ref"), text("commit"))
    }

    /// The files that differ on the branch that was pushed last from those of this one.
    fn changed_by_the_worker(&self) -> Vec<String> {
        self.over_the_fake(&["fetch", "-q"], &self.pushed().0)
            .expect("its branch");
        let changed = self.git(&["diff", "--name-only", "HEAD", "FETCH_HEAD"]);
        changed.lines().map(str::to_owned).collect()
    }

    /// `files` are all that the branch has from now on.
    fn has(&self, files: &[(&str, &str)]) {
        self.git(&["rm", "-rfq", "."]);
        for (name, text) in files {
            let path = self.clone.path().join(name);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
            std::fs::write(path, text).expect("the file");
        }
        self.git(&["add", "-A", "-f"]);
        self.git(&["commit", "-qm", "the project"]);
        self.over_the_fake(&["push", "-q"], "HEAD:refs/heads/main")
            .expect("the push");
    }
}

impl Drop for DefaultBranch<'_> {
    fn drop(&mut self) {
        let back = self
            .try_git(&["read-tree", "-u", "--reset", &self.before])
            .and_then(|_| self.try_git(&["commit", "-qm", "as before"]))
            .and_then(|_| self.over_the_fake(&["push", "-q"], "HEAD:refs/heads/main"));
        // A second panic would abort the suite.
        if let Err(wrong) = back {
            assert!(std::thread::panicking(), "{wrong}");
            eprintln!("the default branch keeps the files of this test: {wrong}");
        }
    }
}

/// Every text in a value.
fn texts(value: &Value) -> String {
    match value {
        Value::String(text) => format!("{text}\n"),
        Value::Array(items) => items.iter().map(texts).collect(),
        Value::Object(fields) => fields.values().map(texts).collect(),
        _ => String::new(),
    }
}

/// What the model was asked since its rules were set.
struct Asked(Vec<Value>);

impl Asked {
    fn of(api: &Api) -> Self {
        let asked = api.fake_control("/__model", None);
        Self(asked.as_array().cloned().unwrap_or_default())
    }

    /// What the tools of the worker answered, in their order: its longest conversation has all of it.
    fn answers(&self) -> String {
        let of = |request: &Value| request["messages"].as_array().map_or(0, Vec::len);
        let worker = self.0.iter().max_by_key(|request| of(request));
        let said = worker.and_then(|request| request["messages"].as_array());
        let blocks = said
            .into_iter()
            .flatten()
            .filter_map(|m| m["content"].as_array());
        let results = blocks.flatten().filter(|b| b["type"] == "tool_result");
        results.map(|b| texts(&b["content"])).collect()
    }

    /// The first request of the reviewer.
    fn reviewer(&self) -> &Value {
        let first =
            |request: &&Value| texts(&request["messages"][0]).contains("REVIEW-THIS-COMMIT");
        self.0.iter().find(first).expect("the reviewer")
    }
}

/// The steps that `micold-flow show` listed in `said` up to the first report of the pull request: their name, kind and where they are from.
fn shown(said: &str) -> Vec<[&str; 3]> {
    let first = said
        .lines()
        .take_while(|line| !line.starts_with("on-red ("));
    let steps = first.filter_map(|line| line.strip_prefix("  ")?.split_once(". "));
    steps
        .filter_map(|(_, step)| {
            let mut parts = step.rsplitn(3, "  ");
            let (from, kind) = (parts.next()?, parts.next()?);
            Some([parts.next()?, kind, from])
        })
        .collect()
}

/// The steps that the program gave the worker in `said`: their name and kind.
fn given(said: &str) -> Vec<(&str, &str)> {
    let steps = said.lines().filter_map(|line| line.strip_prefix("step "));
    steps
        .filter_map(|step| {
            let (id_and_kind, name) = step.split_once("): ")?;
            Some((name, id_and_kind.split_once(" (")?.1))
        })
        .collect()
}

/// US1.1, US1.6, US2.1, US2.2, US3.1, US3.2, US6.1, SC-001 to SC-003, SC-006: a project in another language goes from its issue to the merged pull request by
/// its flow, and its worker closes the issue before its pod goes. The worker changes the check and the rubric on its branch, and those of the default branch run. The next task, with the
/// flow files gone, gets the light preset.
#[test]
fn f1_a_project_goes_from_its_issue_to_the_merge_by_its_flow_and_without_one_by_the_preset() {
    let Some(cluster) = cluster_or_skip("workers::f1") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let branch = DefaultBranch::of(&api);
    branch.has(&PROJECT);
    let issue = format!("{BRIEF}\n\nAcceptance:\n- {}\n", ACCEPTANCE.join("\n- "));
    api.fake_control(
        "/__issue",
        Some(
            &json!({"repo": REPO, "number": ISSUE, "title": "Count words",
            "body": issue, "labels": []}),
        ),
    );
    let green = json!([{"name": "build", "conclusion": "SUCCESS"}]);
    let pull =
        json!({"repo": REPO, "number": PULL, "state": "OPEN", "head": "pushed", "checks": green});
    api.fake_control("/__pr", Some(&pull));
    let crew = Crew::start(&api, "e2e-f1");
    // The worker's pod has the same image.
    let program = "ls $CLAUDE_CODE_PLUGIN_SEED_DIR/cache/micold/micold-flow/*/bin/micold-flow";
    let program = on_daemon(&cluster, &crew.daemon, program);
    let program = Path::new(program.trim());
    assert!(program.is_absolute(), "{program:?}");
    let rules = include_str!("flow/rules.json")
        .replace("{{micold-flow}}", program.to_str().expect("a path"));
    let mut rules: Value = serde_json::from_str(&rules).expect("the rules");
    api.fake_control("/__model", Some(&rules));

    let enqueue = |title: &str, issue: Value| {
        let mut task = json!({"project": "repo", "title": title, "brief": BRIEF});
        if !issue.is_null() {
            task["issue"] = issue;
        }
        let made = crew.tools.call("enqueue_task", task);
        made["id"].as_str().expect("a task id").to_owned()
    };
    let task = enqueue("one", json!({ "number": ISSUE }));
    let (_, daemon) = crew.run_task(&task, STARTS);
    // While its pod is sure to be there. The hand-off's command starts the forwarder again in its own.
    reaches_the_fake(&cluster, &daemon);
    let said = || format!("the worker's tools said:\n{}", Asked::of(&api).answers());
    let what = "the pull request that waits for the owner";
    api.until_explained(what, WORKS, said, || {
        (crew.task(&task)?["phase"] == "review_ship").then_some(())
    });

    let asked = Asked::of(&api);
    let said = asked.answers();
    let steps: Vec<_> = shown(&said)
        .iter()
        .map(|[name, kind, _]| (*name, *kind))
        .collect();
    assert_eq!(
        given(&said),
        steps,
        "in the order that `show` prints: {said}"
    );
    let own = [
        ("sh test.sh", "command"),
        ("count", "review"),
        ("echo licences of the default branch", "command"),
    ];
    assert_eq!(steps[3..6], own, "{said}");
    assert!(said.contains("\nchecked by the default branch\n"), "{said}");
    assert!(!said.contains("checked by the branch"), "{said}");
    let reviewer = asked.reviewer();
    let instructions = texts(&reviewer["system"]);
    assert!(
        instructions.contains("Rubric of the default branch"),
        "{instructions}"
    );
    assert!(
        !instructions.contains("Rubric of the branch"),
        "{instructions}"
    );
    assert_eq!(reviewer["output_config"]["effort"], "low");
    let tools: Vec<&Value> = reviewer["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| &t["name"])
        .collect();
    for tool in ["Read", "Grep"] {
        assert!(tools.contains(&&json!(tool)), "{tool}: {tools:?}");
    }
    for tool in ["Edit", "Write", "Bash", "Agent"] {
        assert!(!tools.contains(&&json!(tool)), "{tool}: {tools:?}");
    }
    assert_eq!(
        branch.changed_by_the_worker(),
        [
            ".micold/flow/flow.toml",
            ".micold/flow/steps/count/rubric.md",
            "wordcount.py"
        ]
    );

    // The parked worker's pod goes while its pull request waits (#2968), so the hand-off is in a new one: waited
    // for, as an approval that came first would find the old one.
    let pods = format!("micold.dev/daemon={daemon}");
    api.until("the parked worker's pod to go", STARTS, || {
        kubectl(&cluster, &["get", "pods", "-l", &pods, "-o", "name"])
            .is_empty()
            .then_some(())
    });

    // The worker's hand-off comments on the issue and closes it with `gh`.
    let item = Reviewed { task, pr: PULL };
    let merged = merges(&api, PULL);
    ok(
        decide(&api, &item, "approve", &branch.pushed().1),
        "decide_task",
    );
    api.until("the merge", Duration::from_secs(90), || {
        (crew.task(&item.task)?["phase"] == "handoff").then_some(())
    });
    assert_eq!(merges(&api, PULL), merged + 1);

    // The hand-off, in the session that is still open: its pod stays until the issue is dealt with.
    let said = || format!("the worker's tools said:\n{}", Asked::of(&api).answers());
    api.until_explained("the closed issue", WORKS, said, || {
        let issues = api.fake_control("/__issues", None);
        let mut issues = issues.as_array()?.iter();
        let issue = issues.find(|i| i["repo"] == REPO && i["number"] == ISSUE)?;
        (issue["state"] == "closed").then_some(())
    });
    let comments = api.fake_control("/__comments", None);
    let comments = comments.as_array().expect("comments").iter();
    let of_issue = comments
        .filter(|c| c["repo"] == REPO && c["number"] == ISSUE)
        .map(|c| c["body"].as_str().expect("a comment"));
    // The orchestrator posted the plan there when the worker handed it in.
    let (plans, results): (Vec<_>, Vec<_>) = of_issue.partition(|c| c.starts_with(PLAN));
    let ([plan], [result]) = (&plans[..], &results[..]) else {
        panic!("the plan and one comment of the hand-off, not {plans:?} and {results:?}");
    };
    assert!(plan.contains("Split at any white space."), "{plan}");
    for line in ACCEPTANCE {
        assert!(result.contains(&format!("- {line}: holds")), "{result}");
    }
    // The worker reports the hand-off after it closed the issue.
    api.until("the item is DONE", WORKS, || {
        (crew.task(&item.task)?["phase"] == "done").then_some(())
    });
    crew.gone(&daemon, RELEASED);

    // Only the first rule: the worker looks at its flow and says no more.
    let first = rules.as_array_mut().and_then(Vec::pop).expect("a rule");
    api.fake_control("/__model", Some(&json!([first])));
    let without: Vec<_> = PROJECT
        .into_iter()
        .filter(|(name, _)| !name.starts_with(".micold"))
        .collect();
    branch.has(&without);
    let (_, daemon) = crew.run_task(&enqueue("two", Value::Null), STARTS);
    let said = api.until("the first step of the preset", WORKS, || {
        let said = Asked::of(&api).answers();
        (!given(&said).is_empty()).then_some(said)
    });
    assert_eq!(given(&said), [("ready", "prompt")], "{said}");
    let shown = shown(&said);
    assert!(shown.iter().all(|[_, _, from]| *from == "preset"), "{said}");
    let names: Vec<_> = shown.iter().map(|[name, ..]| *name).collect();
    assert_eq!(names, ["ready", "write-plan", "build", "review", "open-pr"]);
    let arguments = crew.in_worktree(&daemon, "tr '\\0' '\\n' <$p/cmdline");
    assert!(
        arguments.contains("You did not write this change."),
        "{arguments}"
    );
}
