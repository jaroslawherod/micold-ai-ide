//! The Spec Kit preset's flows, from a label to a merged pull request (#3062 US1, T011): a real orchestrator, a real
//! daemon and the flow program. What `claude` would do with the flow is done by the test, as in `flow_worker.rs`: it
//! calls the program, follows its answers, asks its coordinator and runs the `gh api` lines that the step of
//! `choose-flow` writes, against the fake GitHub through the stand-in `gh`.

use std::collections::BTreeMap;

use super::flow_start::{flow_of, publish, FLOW};
use super::flow_worker::{commits, names, put, Launched};
use super::*;
use crate::ws_support::Ws;

const SPEC_KIT: &str = "framework = 1\npreset = \"spec-kit\"\n";
/// The skills of Spec Kit that the preset's steps of S1 use.
const SKILLS: [&str; 3] = [
    "speckit-bugfix-report",
    "speckit-bugfix-patch",
    "speckit-bugfix-verify",
];

/// The files of a project that states the preset, with `own` entries in its flow file, and has Spec Kit installed.
pub(super) fn spec_kit(own: &str) -> Vec<(&'static str, String)> {
    let mut files = vec![(FLOW, format!("{SPEC_KIT}{own}"))];
    for name in SKILLS {
        let path = Box::leak(format!(".claude/skills/{name}/SKILL.md").into_boxed_str());
        files.push((path, format!("---\nname: {name}\n---\nDo it.\n")));
    }
    files
}

/// The task of an issue with these labels, at work by the preset.
pub(super) struct Task {
    pub(super) row: WorkerRecord,
    pub(super) launched: Launched,
    pub(super) issue: u64,
    /// The folder that holds the stand-in `gh`.
    bin: tempfile::TempDir,
}

impl Task {
    pub(super) async fn started(
        stand: &Stand,
        office: &Office,
        issue: u64,
        labels: &[&str],
    ) -> Self {
        Self::with_flow(stand, office, issue, labels, "").await
    }

    /// [`Self::started`] with `own` entries in the project's flow file.
    pub(super) async fn with_flow(
        stand: &Stand,
        office: &Office,
        issue: u64,
        labels: &[&str],
        own: &str,
    ) -> Self {
        stand.listener.github.label("acme/a", issue, labels);
        let (row, _) = stand.by_flow(office, &spec_kit(own), Some(issue)).await;
        let bin = tempfile::tempdir().unwrap();
        let gh = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/gh.py");
        std::os::unix::fs::symlink(gh, bin.path().join("gh")).unwrap();
        let launched = Launched::last_in(&stand.worktree(&row));
        Self {
            row,
            launched,
            issue,
            bin,
        }
    }

    /// The `gh api` lines of the step of `choose-flow`, as its text has them, with the flow's names in them.
    fn writes_the_label(&self, stand: &Stand, flow: &str, others: &[&str]) {
        let text = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../flow/steps/choose-flow/instructions.md");
        let text = std::fs::read_to_string(text).unwrap();
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("gh api "))
            .collect();
        let [add, remove] = lines[..] else {
            panic!("one line that adds and one that removes: {lines:?}");
        };
        let filled = |line: &str| {
            line.replace("{owner}/{repo}", "acme/a")
                .replace("<n>", &self.issue.to_string())
                .replace("<name>", flow)
        };
        let mut script = vec![filled(add)];
        script.extend(
            others
                .iter()
                .map(|other| filled(remove).replace("<other>", other)),
        );
        let path = format!(
            "{}:{}",
            self.bin.path().display(),
            std::env::var("PATH").unwrap()
        );
        for line in script {
            let ran = std::process::Command::new("sh")
                .args(["-c", &line])
                .env("PATH", &path)
                .env("MICOLD_FAKE_GITHUB", &stand.listener.github.base)
                .env("GH_TOKEN", "fake-good")
                .output()
                .unwrap();
            let wrong = String::from_utf8_lossy(&ran.stderr);
            assert!(ran.status.success(), "{line}: {wrong}");
        }
    }

    /// The labels of the issue on GitHub.
    pub(super) fn labels(&self, stand: &Stand) -> Vec<String> {
        let gh = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/gh.py");
        let ran = std::process::Command::new(gh)
            .args(["api", &format!("repos/acme/a/issues/{}", self.issue)])
            .env("MICOLD_FAKE_GITHUB", &stand.listener.github.base)
            .env("GH_TOKEN", "fake-good")
            .output()
            .unwrap();
        let issue: Value = serde_json::from_slice(&ran.stdout).unwrap();
        let labels = issue["labels"].as_array().unwrap().iter();
        let mut labels: Vec<String> = labels
            .map(|label| label["name"].as_str().unwrap().to_owned())
            .collect();
        labels.sort();
        labels
    }

    /// The worker goes to the step of `choose-flow`, chooses `flow` by `why`, writes the flow label in place of
    /// `others` and ends the step.
    pub(super) fn chooses(&self, stand: &Stand, flow: &str, why: &str, others: &[&str]) {
        self.launched.walks_to("choose-flow/1");
        self.launched.asks(&["flow", flow, why]);
        self.writes_the_label(stand, flow, others);
        self.launched.asks(&["done", "choose-flow/1"]);
    }

    /// The names of the steps that `show --flow` lists up to the first report of the pull request.
    fn listed(&self, flow: &str) -> Vec<String> {
        // The files that the start read; the worktree is a clone of another repository and has none of them.
        let root = tempfile::tempdir().unwrap();
        put(root.path(), &spec_kit(""));
        let (shown, others) = self.launched.asks(&[
            "show",
            "--flow",
            flow,
            "--root",
            root.path().to_str().unwrap(),
        ]);
        let mut names = Vec::new();
        let mut action = String::new();
        for line in std::iter::once(&*shown).chain(others.lines()) {
            let line = line.trim();
            if let Some((name, _)) = line.split_once(" (") {
                action = name.to_owned();
            }
            if action == "on-red" {
                break;
            }
            if let Some((number, rest)) = line.split_once(". ") {
                if number.parse::<u32>().is_ok() {
                    names.push(rest.split("  ").next().unwrap().to_owned());
                }
            }
        }
        names
    }

    /// The steps of the task's card, by state.
    async fn card(&self, ws: &mut Ws) -> Value {
        let task = self.row.task.clone().unwrap();
        let ask = json!({"id": 1, "type": "get_task_steps", "task": task});
        let mut said = Value::Null;
        for _ in 0..200 {
            said = ws.ask(ask.clone()).await;
            if said["type"] == "task_steps" {
                break;
            }
            tokio::time::sleep(LOOK).await;
        }
        said["steps"].clone()
    }

    /// The plan is handed in and the worker goes on in Implement.
    pub(super) async fn hands_in_the_plan(&self, stand: &Stand) {
        let plan = json!({"plan": "make it blue"});
        stand
            .worker_says(&self.row, "record_plan", plan)
            .await
            .unwrap();
    }
}

/// The names of what `walks` did.
fn all_names(did: &[(String, String)]) -> Vec<String> {
    names(did).into_iter().map(str::to_owned).collect()
}

/// No call that merges or turns auto-merge on came from the worker: the runtime merges, after the approval.
fn no_merge_was_asked(stand: &Stand, number: u64, merges: usize) {
    let requests = stand.listener.github.requests().into_iter();
    let merged: Vec<_> = requests
        .filter(|r| {
            (r.method == "PUT" && r.path == format!("/repos/acme/a/pulls/{number}/merge"))
                || r.path.ends_with("/auto_merge")
        })
        .collect();
    assert_eq!(merged.len(), merges, "{merged:?}");
}

/// A labelled task goes by the flow's steps and no other's to a merged pull request and its hand-off.
async fn goes_to_merged(
    flow: &str,
    labels: &[&str],
    issue: u64,
    number: u64,
) -> BTreeMap<String, ()> {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = Task::started(&stand, &office, issue, labels).await;
    let mut did = vec!["ready".to_owned()];
    task.launched.asks(&["next"]);
    task.chooses(&stand, flow, "label", &[]);
    did.push("choose-flow".to_owned());
    did.extend(all_names(&task.launched.walks(&["next"])));
    task.hands_in_the_plan(&stand).await;
    let at = stand.worktree(&task.row);
    commits(&at, "blue.txt", "blue\n");
    did.extend(all_names(&task.launched.walks(&["at", "implement"])));
    assert_eq!(did, task.listed(flow), "{flow}");

    let mut ws = stand.api.client().await;
    let card = task.card(&mut ws).await;
    assert_eq!(card["flow"], flow, "{card}");

    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    stand.reports(&task.row, number, green).await;
    stand.is_merged(&office, &task.row, number).await;
    stand.is_asked(&task.row, 1).await;
    let launched = Launched::last_in(&at);
    assert_eq!(all_names(&launched.walks(&["at", "done"])), ["hand-off"]);
    // The one merge is the runtime's.
    no_merge_was_asked(&stand, number, 1);
    assert!(task.labels(&stand).contains(&format!("flow:{flow}")));
    did.into_iter().map(|name| (name, ())).collect()
}

/// US1.1, SC-002: a bug from its label to merged, by its own steps.
#[tokio::test(flavor = "multi_thread")]
async fn a_labelled_bug_goes_by_its_flow_to_a_merged_pull_request() {
    let did = goes_to_merged("bug", &["flow:bug", "bug"], 3101, 3201).await;
    for step in ["patch-spec", "review-patch", "review-chore"] {
        assert!(!did.contains_key(step), "{step}");
    }
}

/// FR-003: the flow label wins over the type label, and the type label stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_flow_label_wins_over_a_type_label_of_a_chore() {
    let did = goes_to_merged("chore", &["bug", "flow:chore"], 3102, 3202).await;
    assert!(did.contains_key("review-chore") && !did.contains_key("review"));
}

/// US1.1 for `bugfix`: the specification is patched and reviewed before the fix.
#[tokio::test(flavor = "multi_thread")]
async fn a_labelled_bugfix_patches_its_specification_first() {
    let did = goes_to_merged("bugfix", &["flow:bugfix"], 3103, 3203).await;
    assert!(did.contains_key("patch-spec") && did.contains_key("review-patch"));
}

/// US1.2: two flow labels are asked once, with no plan before the answer, and then one label stays.
#[tokio::test(flavor = "multi_thread")]
async fn two_flow_labels_are_asked_before_any_plan_and_one_label_stays() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = Task::started(&stand, &office, 3104, &["flow:bug", "flow:chore"]).await;
    task.launched.asks(&["next"]);
    task.launched.walks_to("choose-flow/1");
    let ask = json!({"subject": "Which flow?", "body": "Two flow labels.",
        "options": ["bug", "chore"], "request_id": "flow-1"});
    stand
        .worker_says(&task.row, "ask_coordinator", ask)
        .await
        .unwrap();
    // Nothing is planned before the answer: the step stays.
    assert_eq!(task.launched.step().0, "choose-flow/1");
    let phase = stand.task(&office, task.row.task.as_ref().unwrap()).await["phase"].clone();
    assert!(phase == "todo" || phase == "plan", "{phase}");
    let answer = json!({"request_id": "flow-1", "text": "bug"});
    stand
        .call(&office, "answer_question", answer)
        .await
        .unwrap();
    task.launched.asks(&["answered"]);
    task.launched.asks(&["flow", "bug", "answer"]);
    task.writes_the_label(&stand, "bug", &["chore"]);
    task.launched.asks(&["done", "choose-flow/1"]);
    assert_eq!(task.labels(&stand), ["flow:bug"]);
    assert_eq!(task.launched.step().0, "write-plan/1");
}

/// US1.3: an issue without a label gets the label of the flow that its text decided.
#[tokio::test(flavor = "multi_thread")]
async fn an_issue_without_a_label_gets_the_label_of_the_chosen_flow() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = Task::started(&stand, &office, 3105, &[]).await;
    task.launched.asks(&["next"]);
    task.chooses(&stand, "bug", "text", &[]);
    assert_eq!(task.labels(&stand), ["flow:bug"]);
}

/// US1.4: a specification that turns out wrong makes the plan invalid, and the flow is chosen anew; the card and the
/// issue name the new one.
#[tokio::test(flavor = "multi_thread")]
async fn a_bug_whose_specification_is_wrong_changes_its_flow() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = Task::started(&stand, &office, 3106, &["flow:bug"]).await;
    task.launched.asks(&["next"]);
    task.chooses(&stand, "bug", "label", &[]);
    task.launched.walks(&["next"]);
    task.hands_in_the_plan(&stand).await;
    task.launched.asks(&["at", "implement"]);

    let reason = json!({"reason": "the specification describes it wrongly"});
    stand
        .worker_says(&task.row, "report_plan_invalid", reason)
        .await
        .unwrap();
    task.launched.asks(&["at", "plan"]);
    task.launched.asks(&["choose"]);
    task.chooses(&stand, "bugfix", "text", &["bug"]);
    assert_eq!(task.labels(&stand), ["flow:bugfix"]);
    let did = task.launched.walks(&["next"]);
    assert_eq!(all_names(&did), ["plan-for-flow", "review-plan"]);
    task.hands_in_the_plan(&stand).await;
    let at = stand.worktree(&task.row);
    commits(&at, "blue.txt", "blue\n");
    let did = all_names(&task.launched.walks(&["at", "implement"]));
    assert_eq!(did[..2], ["patch-spec", "review-patch"], "{did:?}");
    let mut ws = stand.api.client().await;
    assert_eq!(task.card(&mut ws).await["flow"], "bugfix");
}

/// US1.5: a review that finds a fault is done again by a fresh agent, and the third asks the coordinator.
#[tokio::test(flavor = "multi_thread")]
async fn a_review_with_faults_is_read_again_and_the_third_asks() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = Task::started(&stand, &office, 3107, &["flow:bug"]).await;
    task.launched.asks(&["next"]);
    task.chooses(&stand, "bug", "label", &[]);
    task.launched.walks(&["next"]);
    task.hands_in_the_plan(&stand).await;
    task.launched.asks(&["at", "implement"]);
    task.launched.walks_to("review/1");
    let mut last = String::new();
    for _ in 0..3 {
        task.launched.walks_to("review/1");
        task.launched.asks(&["begin", "review/1"]);
        last = task.launched.calls(&["verdict", "review/1", "changes"]).1;
    }
    assert!(last.starts_with("stop: ask your coordinator"), "{last}");
    let flow = flow_of(stand.dir(), task.row.task.as_ref().unwrap()).await;
    assert!(flow.is_some());
    no_merge_was_asked(&stand, 0, 0);
}

/// US3, FR-011: a project without Spec Kit's skills is refused the start, with every one of them named.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_without_spec_kit_is_refused_its_start_naming_every_skill() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let flow = SPEC_KIT.to_owned();
    publish(stand.listener.hub.path(), "acme/a", |root| {
        put(root, &[(FLOW, flow)]);
    });
    let task = stand.enqueue(&office, "one").await;
    let (error, _) = stand.refused(&office, &task).await;
    for name in SKILLS {
        let reason = format!(
            ".micold/flow/flow.toml:2: the preset \"spec-kit\" needs the skill \"{name}\", which .claude/skills does not have"
        );
        assert!(error.message.contains(&reason), "{}", error.message);
    }
}

/// US3 scenario 1 and 3: a project with only the preset runs a bug with its check command, and an entry for the flow
/// `bug` alone runs in a `bug` task and not in a `chore` task.
#[tokio::test(flavor = "multi_thread")]
async fn a_projects_entry_for_one_flow_runs_in_its_tasks_alone() {
    let own = "[actions.check]\nafter = [{ run = \"echo checked\", flow = \"bug\" }]\n";
    let mut listed = Vec::new();
    for (issue, flow) in [(3108, "bug"), (3109, "chore")] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let task = Task::with_flow(&stand, &office, issue, &[&format!("flow:{flow}")], own).await;
        task.launched.asks(&["next"]);
        task.chooses(&stand, flow, "label", &[]);
        task.launched.walks(&["next"]);
        task.hands_in_the_plan(&stand).await;
        let at = stand.worktree(&task.row);
        commits(&at, "blue.txt", "blue\n");
        listed.push(all_names(&task.launched.walks(&["at", "implement"])));
    }
    let [bug, chore] = &listed[..] else {
        panic!("{listed:?}");
    };
    assert!(bug.iter().any(|step| step == "echo checked"), "{bug:?}");
    assert!(
        !chore.iter().any(|step| step == "echo checked"),
        "{chore:?}"
    );
}
