//! An epic on the board by the Spec Kit preset (#3062 US8, T035): its plan in the issue or in a file, reviewed
//! and sealed, one issue for each milestone, and the end of the epic with the last of them. A real orchestrator,
//! a real daemon and the flow program, as in `flow_named.rs`; the helpers of `micold-flow epic` reach the fake
//! GitHub through the stand-in `gh`, as `claude` would run them.

use super::flow_named::Task;
use super::flow_worker::{commits, events, names, Launched};
use super::*;

const LEFT_OPEN: &str = "issue_left_open";
/// What stands before and behind the plan in the epic's text.
const BEFORE: &str = "As a user I want a cart.\n\n## Acceptance\n\n- A cart can be paid\n";

/// A plan section in the form of the framework, with these milestones: title, flow and dependencies. Each
/// test has titles of its own: the played GitHub is one for all tests of a process.
pub(super) fn plan(epic: u64, milestones: &[(&str, &str, &str)]) -> String {
    let row = |(n, (title, flow, depends)): (usize, &(&str, &str, &str))| {
        format!("| M{n} | {title} {epic} | {flow}, default | {depends} | - |")
    };
    let section = |(n, (title, _, _)): (usize, &(&str, &str, &str))| {
        format!(
            "#### M{n} {title} {epic}\n\n{title} works.\n\n**Acceptance**\n- It does {n}\n\n\
             **Tests**\n- test_{n}"
        )
    };
    let numbered = || (1..).zip(milestones);
    let rows: Vec<String> = numbered().map(row).collect();
    let sections: Vec<String> = numbered().map(section).collect();
    format!(
        "<!-- plan:start -->\n\n## Plan\n\n### Goal\n\nA cart.\n\n### Scope\n\n- the cart\n\n\
         ### Out of scope\n\nNone.\n\n### Dependency order\n\nM1 first.\n\n### Risks\n\nNone.\n\n\
         ### Decisions\n\n- REST, as the repository does\n\n### Milestones\n\n\
         | ID | Milestone | Flow, effort | Depends on | Task |\n|---|---|---|---|---|\n{}\n\n{}\n\n\
         <!-- plan:end -->\n",
        rows.join("\n"),
        sections.join("\n\n")
    )
}

pub(super) const TWO: [(&str, &str, &str); 2] =
    [("Cart", "chore", "-"), ("Payment", "chore", "M1")];

/// What the worker of an epic's plan task does with GitHub.
impl Task {
    /// The text of an issue.
    fn text_of(&self, stand: &Stand, issue: u64) -> String {
        let read = self.gh(stand, &[&format!("repos/acme/a/issues/{issue}")]);
        read["body"].as_str().unwrap().to_owned()
    }

    /// The step `write-epic-plan` with the plan in the epic: `section` in place of one that is there, and
    /// all around it as it is.
    fn writes_the_plan(&self, stand: &Stand, section: &str) {
        let text = self.text_of(stand, self.issue);
        let around = text.split_once("<!-- plan:start -->");
        let before = around.map_or(&*text, |(before, _)| before);
        let body = format!("{}\n{section}", before.trim_end());
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), json!({ "body": body }).to_string()).unwrap();
        let path = format!("repos/acme/a/issues/{}", self.issue);
        let input = file.path().to_str().unwrap();
        self.gh(stand, &["-X", "PATCH", &path, "--input", input]);
    }

    /// `micold-flow epic <call> <number> …`: it ends with `code`, and says this.
    fn epic(&self, stand: &Stand, code: i32, args: &[&str]) -> String {
        let args = [&["epic"], args].concat();
        let (ended, said) = self.helper(stand, &args);
        assert_eq!(ended, Some(code), "{args:?}: {said}");
        said
    }

    /// The reviewer's read of a plan in the issue: the digest that its answer ends with.
    fn reviews_the_plan(&self, stand: &Stand) -> String {
        let said = self.epic(stand, 0, &["read", &self.issue.to_string()]);
        let digest = said.lines().find_map(|line| line.strip_prefix("digest: "));
        digest.unwrap_or_else(|| panic!("{said}")).to_owned()
    }

    /// The issues of the epic on GitHub, in their order.
    fn issues_of(&self, stand: &Stand) -> Vec<u64> {
        let path = format!("repos/acme/a/issues/{}/sub_issues", self.issue);
        let rows = self.gh(stand, &[&path]);
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| row["number"].as_u64().unwrap()).collect()
    }
}

/// The plan task of the epic `epic` at work, with its flow chosen, its plan's plan handed in and Implement
/// entered. The names of the steps that it was given.
async fn an_epic_is_started(
    stand: &Stand,
    office: &Office,
    epic: u64,
    labels: &[&str],
) -> (Task, Vec<String>) {
    let github = &stand.listener.github;
    github.file("acme/a", epic, "Cart", BEFORE, labels);
    let task = Task::started(stand, office, epic, labels).await;
    task.launched.asks(&["next"]);
    task.chooses(stand, "plan", "label", &[]);
    let mut did = vec!["ready".to_owned(), "choose-flow".to_owned()];
    let planned = task.launched.walks(&["next"]);
    did.extend(names(&planned).into_iter().map(str::to_owned));
    task.hands_in_the_plan(stand).await;
    task.launched.asks(&["at", "implement"]);
    (task, did)
}

/// The plan of an epic in the issue, from the start of its task to the report without a pull request, with a
/// review that finds no fault; `section` is the plan that is written.
pub(super) async fn a_plan_is_written(
    stand: &Stand,
    office: &Office,
    epic: u64,
    section: &str,
) -> (Task, Vec<String>) {
    let (task, mut did) = an_epic_is_started(stand, office, epic, &["flow:plan"]).await;
    let mut digest = String::new();
    let (seal, before) = task
        .launched
        .walks_to_doing("seal-epic", |step| match step {
            "write-epic-plan" => {
                task.writes_the_plan(stand, section);
                task.epic(stand, 0, &["check", &epic.to_string()]);
            }
            "review-epic" => digest = task.reviews_the_plan(stand),
            _ => {}
        });
    did.extend(before);
    let number = epic.to_string();
    task.epic(stand, 0, &["seal", &number, "--reviewed", &digest]);
    task.launched.asks(&["done", &seal]);
    did.push("seal-epic".to_owned());
    (task, did)
}

/// The worker reports that its work is done, without a pull request, and stands at the hand-off.
async fn reports_done(stand: &Stand, task: &Task) -> Launched {
    let (next, _) = task.launched.asks(&["next"]);
    assert_eq!(next, "wait: report that the work is done");
    let done = json!({"outcome": "succeeded", "body": "the plan is in the epic"});
    let said = stand.worker_says(&task.row, "report_done", done).await;
    said.unwrap();
    stand.is_asked(&task.row, 1).await;
    Launched::last_in(&stand.worktree(&task.row))
}

/// The hand-off of a plan task: its one step creates the issues.
fn creates_the_issues(stand: &Stand, task: &Task, hand_off: &Launched) -> String {
    let mut said = String::new();
    let did = hand_off.walks_doing(&["at", "done"], |step| {
        assert_eq!(step, "create-epic-issues");
        said = task.epic(stand, 0, &["issues", &task.issue.to_string()]);
    });
    assert_eq!(names(&did), ["create-epic-issues"]);
    said
}

async fn reports_the_issue_open(stand: &Stand, office: &Office, task: &Task, body: &str) -> Value {
    // What the step has it say: the issues of the epic in `body` and in `remaining`.
    let report = json!({"prs_merged": true, "issue": "open", "body": body, "remaining": [body]});
    let said = stand
        .worker_says(&task.row, "report_hand_off", report)
        .await;
    said.unwrap();
    until("the coordinator is told", async || {
        !events(stand.dir(), &office.coordinator, LEFT_OPEN)
            .await
            .is_empty()
    })
    .await;
    let mut told = events(stand.dir(), &office.coordinator, LEFT_OPEN).await;
    told.remove(0)
}

/// US8.1, US8.2, US8.4, US8.5: the plan stands in the epic with the text around it as it was; a review fault
/// makes no issue; a plan changed after its review is reviewed again; there is no pull request; a hand-off that
/// stopped half way and one run again make no issue twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_in_the_epic_is_reviewed_as_it_stands_and_makes_its_issues_once() {
    const EPIC: u64 = 3161;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (task, mut did) = an_epic_is_started(&stand, &office, EPIC, &["flow:plan"]).await;
    let number = EPIC.to_string();
    let faulty = plan(EPIC, &[("Cart", "chore", "M2"), ("Payment", "chore", "-")]);
    let (review, before) = task.launched.walks_to_doing("review-epic", |step| {
        if step == "write-epic-plan" {
            task.writes_the_plan(&stand, &faulty);
        }
    });
    did.extend(before);
    task.launched.asks(&["begin", &review]);
    task.reviews_the_plan(&stand);
    task.launched.asks(&["verdict", &review, "changes"]);
    assert_eq!(task.issues_of(&stand), Vec::<u64>::new());

    // The fault is corrected, and a later review finds none.
    task.writes_the_plan(&stand, &plan(EPIC, &TWO));
    let mut digest = String::new();
    let (seal, before) = task.launched.walks_to_doing("seal-epic", |step| {
        assert_eq!(step, "review-epic");
        digest = task.reviews_the_plan(&stand);
    });
    did.extend(before);

    // The text changes between the review and the seal: the seal is refused, and the review comes back.
    task.writes_the_plan(&stand, &plan(EPIC, &TWO).replace("A cart.", "A basket."));
    let said = task.epic(&stand, 1, &["seal", &number, "--reviewed", &digest]);
    assert!(said.contains("review it again"), "{said}");
    task.launched
        .asks(&["failed", &seal, "the plan changed after its review"]);
    let at = stand.worktree(&task.row);
    git(&at, &["commit", "-q", "--allow-empty", "-m", "review anew"]);
    let mut again = Vec::new();
    let (seal, before) = task.launched.walks_to_doing("seal-epic", |step| {
        again.push(step.to_owned());
        digest = task.reviews_the_plan(&stand);
    });
    assert_eq!(
        (again, before),
        (
            vec!["review-epic".to_owned()],
            vec!["review-epic".to_owned()]
        )
    );
    task.epic(&stand, 0, &["seal", &number, "--reviewed", &digest]);
    task.launched.asks(&["done", &seal]);
    did.push("seal-epic".to_owned());

    // The steps are those of `show --flow plan`; `open-flow-pr` is for a plan kept as a file.
    let mut listed = task.listed("plan");
    assert_eq!(listed.pop().as_deref(), Some("open-flow-pr"));
    assert_eq!(did, listed);
    let text = task.text_of(&stand, EPIC);
    assert!(text.starts_with(BEFORE.trim_end()), "{text}");
    let hand_off = reports_done(&stand, &task).await;
    assert!(stand
        .listener
        .github
        .requests()
        .iter()
        .all(|r| !r.path.ends_with("/pulls") || r.method != "POST"));

    // The second issue is not filed the first time; the call is made again, and once more.
    stand
        .listener
        .github
        .refuse_filing(&format!("M2: Payment {EPIC}"));
    let did = hand_off.walks_doing(&["at", "done"], |step| {
        assert_eq!(step, "create-epic-issues");
        task.epic(&stand, 2, &["issues", &number]);
        assert_eq!(task.issues_of(&stand).len(), 1);
        let said = task.epic(&stand, 0, &["issues", &number]);
        assert!(said.contains("1 created, 1 existing"), "{said}");
        let said = task.epic(&stand, 0, &["issues", &number]);
        assert!(said.contains("0 created, 2 existing"), "{said}");
    });
    assert_eq!(names(&did), ["create-epic-issues"]);
    let issues = task.issues_of(&stand);
    let [first, second] = issues[..] else {
        panic!("two: {issues:?}")
    };
    assert!(task
        .text_of(&stand, second)
        .contains(&format!("Blocked by: #{first} (M1)")),);
    let after = task.text_of(&stand, EPIC);
    assert!(after.starts_with(BEFORE.trim_end()), "{after}");
    for line in [
        format!("- [ ] #{first} M1 Cart {EPIC}\n- [ ] #{second} M2 Payment {EPIC}"),
        "<!-- plan:status --> plan: done, milestones: 0/2".to_owned(),
    ] {
        assert!(after.contains(&line), "{line}: {after}");
    }
    let listed = format!("the issues of the epic: #{first}, #{second}");
    let told = reports_the_issue_open(&stand, &office, &task, &listed).await;
    assert!(told["report"].as_str().unwrap().contains(&listed), "{told}");
    let epic = task.gh(&stand, &[&format!("repos/acme/a/issues/{EPIC}")]);
    assert_eq!(epic["state"], "open");
}

/// US8.3: a plan kept as a file has a pull request, and its issues are made only after the merge.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_kept_as_a_file_makes_its_issues_after_the_merge() {
    const EPIC: u64 = 3162;
    const PULL: u64 = 3262;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let labels = ["flow:plan", "plan:file"];
    let (task, mut did) = an_epic_is_started(&stand, &office, EPIC, &labels).await;
    let at = stand.worktree(&task.row);
    let number = EPIC.to_string();
    let file = format!("specs/{EPIC}-cart/plan.md");
    let built = task.launched.walks_doing(&["next"], |step| match step {
        "write-epic-plan" => commits(&at, &file, &plan(EPIC, &TWO)),
        "review-epic" => {
            let said = task.epic(&stand, 0, &["read", &number]);
            assert_eq!(said.trim(), file);
        }
        "seal-epic" => {
            task.epic(&stand, 0, &["seal", &number]);
        }
        _ => {}
    });
    did.extend(names(&built).into_iter().map(str::to_owned));
    assert_eq!(did, task.listed("plan"));
    let said = task.epic(&stand, 1, &["issues", &number]);
    assert!(said.contains("is not on the default branch"), "{said}");
    assert_eq!(task.issues_of(&stand), Vec::<u64>::new());

    let hand_off = stand.goes_to_the_hand_off(&office, &task, PULL).await;
    creates_the_issues(&stand, &task, &hand_off);
    assert_eq!(task.issues_of(&stand).len(), 2);
    let epic = task.text_of(&stand, EPIC);
    assert!(!epic.contains("<!-- plan:start -->"), "{epic}");
    assert!(epic.contains("plan: done, milestones: 0/2"), "{epic}");
}

/// US8.6: an epic that is one deliverable gets no plan and no issue, and the flow is chosen anew.
#[tokio::test(flavor = "multi_thread")]
async fn an_epic_that_is_one_deliverable_is_given_another_flow() {
    const EPIC: u64 = 3163;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let github = &stand.listener.github;
    github.file("acme/a", EPIC, "Cart", BEFORE, &["flow:plan"]);
    let task = Task::started(&stand, &office, EPIC, &["flow:plan"]).await;
    task.launched.asks(&["next"]);
    task.chooses(&stand, "plan", "label", &[]);
    task.launched.walks_to("plan-for-flow");
    // What the step says to do when the flow does not fit.
    task.launched.asks(&["choose"]);
    task.chooses(&stand, "chore", "text", &["plan"]);
    let at = stand.worktree(&task.row);
    let planned = task.launched.walks(&["next"]);
    task.hands_in_the_plan(&stand).await;
    let built = task.launched.walks_doing(&["at", "implement"], |step| {
        if step == "fix" {
            commits(&at, "cart.txt", "a cart\n");
        }
    });
    let mut did = vec!["ready", "choose-flow"];
    did.extend(names(&planned).into_iter().chain(names(&built)));
    assert_eq!(did, task.listed("chore"));
    assert_eq!(task.text_of(&stand, EPIC), BEFORE);
    assert_eq!(task.issues_of(&stand), Vec::<u64>::new());
}

/// What the worker does with the end of an epic: its hand-off report, and what it asks its coordinator.
type End = (Value, Option<Value>);

/// The task of an issue of an epic, by the flow `chore`: to a merged pull request, and its hand-off with the
/// update of the epic. `end` is what the worker does when `progress` hands it the end of the epic.
async fn an_issue_of_the_epic_is_done(
    stand: &Stand,
    office: &Office,
    epic: u64,
    issue: u64,
    number: u64,
    end: impl FnOnce(&Task, &str) -> End,
) {
    let task = Task::started(stand, office, issue, &["flow:chore"]).await;
    let at = stand.worktree(&task.row);
    task.launched.asks(&["next"]);
    task.chooses(stand, "chore", "label", &[]);
    let mut did = vec!["ready".to_owned(), "choose-flow".to_owned()];
    let planned = task.launched.walks(&["next"]);
    did.extend(names(&planned).into_iter().map(str::to_owned));
    task.hands_in_the_plan(stand).await;
    let built = task.launched.walks_doing(&["at", "implement"], |step| {
        if step == "fix" {
            commits(&at, &format!("part{issue}.txt"), "built\n");
        }
    });
    did.extend(names(&built).into_iter().map(str::to_owned));
    assert_eq!(did, task.listed("chore"));
    let hand_off = stand.goes_to_the_hand_off(office, &task, number).await;
    let mut end = Some(end);
    let mut report = json!({"prs_merged": true, "issue": "closed", "body": "each line holds"});
    let mut ask = None;
    let did = hand_off.walks_doing(&["at", "done"], |step| match step {
        "hand-off" => {
            stand.listener.github.issue_is("acme/a", issue, "closed");
            stand.listener.github.referenced("acme/a", issue, number);
        }
        "update-epic" => {
            let said = task.epic(stand, 0, &["progress", &issue.to_string()]);
            if said.contains(&format!("epic close {epic}")) {
                (report, ask) = end.take().unwrap()(&task, &said);
            }
        }
        other => panic!("{other}"),
    });
    assert_eq!(names(&did), ["hand-off", "update-epic"]);
    if let Some(ask) = ask {
        let subject = ask["subject"].as_str().unwrap().to_owned();
        let said = stand.worker_says(&task.row, "ask_coordinator", ask).await;
        said.unwrap();
        let inbox = stand.call(office, "read_inbox", json!({})).await.unwrap();
        let asked = inbox["questions"].to_string();
        assert!(asked.contains(&subject), "{subject}: {inbox}");
    }
    let said = stand
        .worker_says(&task.row, "report_hand_off", report)
        .await;
    said.unwrap();
    stand.nothing_left(office).await;
    stand.is_settled().await;
}

/// A plan task whose two issues exist: the plan task, and their numbers.
async fn an_epic_has_two_issues(stand: &Stand, office: &Office, epic: u64) -> (Task, [u64; 2]) {
    let (task, _) = a_plan_is_written(stand, office, epic, &plan(epic, &TWO)).await;
    let hand_off = reports_done(stand, &task).await;
    creates_the_issues(stand, &task, &hand_off);
    reports_the_issue_open(stand, office, &task, "two issues").await;
    let issues = task.issues_of(stand);
    let issues = issues[..]
        .try_into()
        .unwrap_or_else(|_| panic!("{issues:?}"));
    (task, issues)
}

/// The file with the result, and the one with what is left.
fn files() -> (tempfile::NamedTempFile, tempfile::NamedTempFile) {
    let [result, rest] = [
        "- A cart can be paid: it holds.\n",
        "A cart cannot be paid yet.\n",
    ]
    .map(|text| {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), text).unwrap();
        file
    });
    (result, rest)
}

/// US8.7: the hand-off of the first issue's task writes `milestones: 1/2`; that of the last checks the epic's
/// acceptance lines, closes it and comments the result with the merged pull requests.
#[tokio::test(flavor = "multi_thread")]
async fn the_issues_of_an_epic_count_on_it_and_the_last_one_closes_it() {
    const EPIC: u64 = 3164;
    const PULL: u64 = 3264;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (planner, [first, second]) = an_epic_has_two_issues(&stand, &office, EPIC).await;
    an_issue_of_the_epic_is_done(&stand, &office, EPIC, first, PULL, |_, said| {
        panic!("not the end: {said}")
    })
    .await;
    let text = planner.text_of(&stand, EPIC);
    assert!(text.contains("milestones: 1/2"), "{text}");
    let state = |planner: &Task| {
        planner.gh(&stand, &[&format!("repos/acme/a/issues/{EPIC}")])["state"].clone()
    };
    assert_eq!(state(&planner), "open");

    let number = PULL + 100;
    an_issue_of_the_epic_is_done(&stand, &office, EPIC, second, number, |task, said| {
        assert!(said.contains("milestones: 2/2"), "{said}");
        assert!(said.contains("A cart can be paid"), "{said}");
        let (result, _) = files();
        let (epic, issue) = (EPIC.to_string(), second.to_string());
        let path = result.path().to_str().unwrap();
        task.epic(
            &stand,
            0,
            &["close", &epic, "--issue", &issue, "--result", path],
        );
        let report = json!({"prs_merged": true, "issue": "closed", "body": "the epic is closed"});
        (report, None)
    })
    .await;
    assert_eq!(state(&planner), "closed");
    let comments = planner.gh(&stand, &[&format!("repos/acme/a/issues/{EPIC}/comments")]);
    let result = comments.as_array().unwrap().last().unwrap()["body"]
        .as_str()
        .unwrap()
        .to_owned();
    for part in ["it holds", &format!("#{PULL}"), &format!("#{number}")] {
        assert!(result.contains(part), "{part}: {result}");
    }
}

/// US8.8: an acceptance line that does not hold: the epic stays open, what is left is a further issue of it, in
/// its list, and the coordinator is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_line_that_does_not_hold_keeps_the_epic_open_and_files_the_rest() {
    const EPIC: u64 = 3165;
    const PULL: u64 = 3265;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (planner, [first, second]) = an_epic_has_two_issues(&stand, &office, EPIC).await;
    an_issue_of_the_epic_is_done(&stand, &office, EPIC, first, PULL, |_, said| {
        panic!("not the end: {said}")
    })
    .await;
    let number = PULL + 100;
    an_issue_of_the_epic_is_done(&stand, &office, EPIC, second, number, |task, _| {
        let (result, rest) = files();
        let (epic, issue) = (EPIC.to_string(), second.to_string());
        let said = task.epic(
            &stand,
            0,
            &[
                "left",
                &epic,
                "--issue",
                &issue,
                "--result",
                result.path().to_str().unwrap(),
                "--title",
                "Pay the cart",
                "--body",
                rest.path().to_str().unwrap(),
            ],
        );
        let filed = said.split_whitespace().next().unwrap().to_owned();
        let report = json!({"prs_merged": true, "issue": "closed", "body": "a line does not hold",
            "remaining": [format!("{filed} of the epic #{EPIC}")]});
        let ask = json!({"subject": format!("Left of #{EPIC}: {filed}"), "request_id": "left-1",
            "body": "A cart cannot be paid yet.", "options": ["queue it", "leave it"]});
        (report, Some(ask))
    })
    .await;
    let issues = planner.issues_of(&stand);
    let rest = *issues.last().unwrap();
    assert_eq!(issues.len(), 3, "{issues:?}");
    let text = planner.text_of(&stand, EPIC);
    assert!(
        text.contains(&format!("- [ ] #{rest} Pay the cart")),
        "{text}"
    );
    assert!(text.contains("milestones: 2/3"), "{text}");
    let epic = planner.gh(&stand, &[&format!("repos/acme/a/issues/{EPIC}")]);
    assert_eq!(epic["state"], "open");
}
