//! A feature on the board by the Spec Kit preset (#3062 US2, T028): a design task, then one task for each
//! milestone, over a real orchestrator, a real daemon and the flow program. What `claude` would do is done by the
//! test, as in `flow_named.rs`: it writes and commits the documents, follows the program and reports. The merge of
//! a pull request puts the branch on the default branch of the worker's remote, where the next task finds it.

use super::flow_named::Task;
use super::flow_worker::{commits, events, names, Launched};
use super::*;

const LEFT_OPEN: &str = "issue_left_open";
const GIVEN_UP: &str = "hand_off_given_up";

/// The folder of the feature of `issue`. Each test has an issue of its own: the played GitHub is one for all
/// tests of a process.
fn dir(issue: u64) -> String {
    format!("specs/{issue}-cart")
}

/// A task list whose milestones `M1…` have one task each; those in `ticked` are done.
fn tasks(milestones: u32, ticked: &[u32]) -> String {
    let lines: String = (1..=milestones)
        .map(|n| {
            let mark = if ticked.contains(&n) { 'X' } else { ' ' };
            format!("- [{mark}] T00{n} Build part {n}\n")
        })
        .collect();
    let stages: String = (1..=milestones)
        .map(|n| format!("\n### M{n} — Part {n}\n\n- **Tasks**: T00{n}\n- **Deliverable**: part {n} works.\n"))
        .collect();
    format!("# Tasks\n\n{lines}\n## Milestones\n{stages}")
}

/// The documents that a step of a design writes, each committed.
fn writes(at: &Path, issue: u64, step: &str, milestones: u32) {
    let (file, text) = match step {
        "specify" => ("spec.md", "# The cart\n".to_owned()),
        "design-plan" => ("plan.md", "# How\n".to_owned()),
        "design-tasks" => ("tasks.md", tasks(milestones, &[])),
        _ => return,
    };
    commits(at, &format!("{}/{file}", dir(issue)), &text);
}

impl Stand {
    /// GitHub merged the pull request of the branch in `worktree`: the default branch of its remote holds it.
    fn merges_into_main(&self, worktree: &Path) {
        let base = self.listener.base.lock().unwrap().clone();
        let ours = format!("url.{base}/.insteadOf=https://github.com/");
        git(
            worktree,
            &["-c", &ours, "push", "-q", "origin", "HEAD:main"],
        );
    }

    /// The task that the coordinator queues for `issue` with this title and brief, at work.
    async fn queues(&self, office: &Office, issue: u64, title: &str, brief: &str) -> Task {
        let args =
            json!({"project": A, "title": title, "brief": brief, "issue": {"number": issue}});
        let made = self.call(office, "enqueue_task", args).await.unwrap();
        let (row, _) = self.works_on(office, made["id"].as_str().unwrap()).await;
        Task::at_work(self, row, issue)
    }

    /// What the coordinator was told of hand-offs that left the issue open.
    async fn left(&self, office: &Office) -> Vec<Value> {
        events(self.dir(), &office.coordinator, LEFT_OPEN).await
    }

    /// The task reports its pull request, the owner approves it, the runtime merges it, and its worker stands at
    /// the hand-off.
    async fn goes_to_the_hand_off(&self, office: &Office, task: &Task, number: u64) -> Launched {
        let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
        self.reports(&task.row, number, green).await;
        self.is_merged(office, &task.row, number).await;
        self.merges_into_main(&self.worktree(&task.row));
        self.is_asked(&task.row, 1).await;
        Launched::last_in(&self.worktree(&task.row))
    }

    /// The worker reports its hand-off with what the step's text has it say of `issue`: the next milestone to
    /// queue, or the closed issue.
    async fn reports_the_hand_off(&self, task: &Task, next: Option<&str>) {
        let report = match next {
            Some(queue) => json!({"prs_merged": true, "issue": "open",
                "remaining": [queue], "body": queue}),
            None => json!({"prs_merged": true, "issue": "closed", "body": "each line holds"}),
        };
        let said = self.worker_says(&task.row, "report_hand_off", report).await;
        said.unwrap();
    }
}

/// The line that the milestones of the issue's list have for the next one, as `micold-flow milestones` gives it.
fn next_of(launched: &Launched, issue: u64) -> (String, String) {
    let (first, others) = launched.asks(&["milestones", &issue.to_string()]);
    let all = format!("{first}\n{others}");
    let next = all
        .lines()
        .find_map(|line| line.strip_prefix("next: "))
        .unwrap_or_else(|| panic!("{all}"))
        .to_owned();
    (next, all)
}

/// What a hand-off says for the milestone `id` to be queued (contracts/runner.md, *Hand-off*).
fn queue_of(issue: u64, id: &str) -> String {
    format!(
        "Queue this one task now, unless a task of this issue is on the board: enqueue_task with the same \
         issue #{issue}, title \"cart: {id}\", brief \"Milestone {id} of {}/tasks.md on the default branch.\".",
        dir(issue)
    )
}

/// The design task of `issue`, from its choice to the hand-off that names the first milestone.
async fn a_design_is_merged(
    stand: &Stand,
    office: &Office,
    task: &Task,
    number: u64,
    milestones: u32,
) -> (Vec<String>, String) {
    let at = stand.worktree(&task.row);
    task.launched.asks(&["next"]);
    task.chooses_as(stand, "design", "label", "feature", &[]);
    task.launched.walks(&["next"]);
    task.hands_in_the_plan(stand).await;
    task.launched.asks(&["at", "implement"]);
    // The documents, step by step; the first review of the specification asks for changes.
    let launched = &task.launched;
    writes(&at, task.issue, "specify", milestones);
    let review = launched.walks_to("review-spec");
    launched.asks(&["begin", &review]);
    launched.asks(&["verdict", &review, "changes"]);
    commits(
        &at,
        &format!("{}/spec.md", dir(task.issue)),
        "# The cart\n\nIt holds.\n",
    );
    let did = launched.walks_doing(&["next"], |step| writes(&at, task.issue, step, milestones));
    let did: Vec<String> = names(&did).into_iter().map(str::to_owned).collect();
    let hand_off = stand.goes_to_the_hand_off(office, task, number).await;
    assert_eq!(names(&hand_off.walks(&["at", "done"])), ["hand-off-design"]);
    let (next, list) = next_of(&hand_off, task.issue);
    assert!(
        stand.left(office).await.is_empty(),
        "told before the report"
    );
    stand
        .reports_the_hand_off(
            task,
            Some(&format!("{list}\n{}", queue_of(task.issue, &next))),
        )
        .await;
    until("the coordinator is told", async || {
        !stand.left(office).await.is_empty()
    })
    .await;
    (did, next)
}

/// The task of milestone `id`: its steps up to the report, with its task and those before it ticked in a list
/// of `milestones`.
async fn builds_the_milestone(
    stand: &Stand,
    task: &Task,
    id: u32,
    ticked: &[u32],
    milestones: u32,
) -> Vec<String> {
    let at = stand.worktree(&task.row);
    task.launched.asks(&["next"]);
    task.chooses_as(stand, "milestone", "brief", "feature", &[]);
    task.launched.walks(&["next"]);
    task.hands_in_the_plan(stand).await;
    let did = task.launched.walks_doing(&["at", "implement"], |step| {
        if step == "implement-milestone" {
            commits(&at, &format!("part{id}.txt"), "built\n");
            commits(
                &at,
                &format!("{}/tasks.md", dir(task.issue)),
                &tasks(milestones, ticked),
            );
        }
    });
    names(&did).into_iter().map(str::to_owned).collect()
}

/// The whole feature of `issue` with two milestones, with pull requests from `number` on: its design task and
/// the task of each milestone, all Done and the issue closed. The next milestone is told only after the hand-off
/// of the one before.
pub(super) async fn a_feature_is_built(
    stand: &Stand,
    office: &Office,
    issue: u64,
    number: u64,
) -> [Task; 3] {
    let design = Task::started(stand, office, issue, &["flow:feature"]).await;
    let (did, next) = a_design_is_merged(stand, office, &design, number, 2).await;
    for step in ["review-documents", "design-tasks", "review-tasks"] {
        assert!(did.iter().any(|one| one == step), "{step}: {did:?}");
    }
    assert!(
        !did.iter().any(|one| one == "implement-milestone"),
        "{did:?}"
    );
    assert_eq!(next, "M1");
    let told = stand.left(office).await;
    let [told] = &told[..] else {
        panic!("once: {told:?}")
    };
    let report = told["report"].as_str().unwrap();
    for part in [
        "M1 Part 1: open. part 1 works.",
        "M2 Part 2: open",
        "brief \"Milestone M1",
    ] {
        assert!(report.contains(part), "{part}: {report}");
    }

    let brief = format!(
        "Milestone M1 of {}/tasks.md on the default branch. part 1 works.",
        dir(issue)
    );
    let first = stand.queues(office, issue, "cart: M1", &brief).await;
    let did = builds_the_milestone(stand, &first, 1, &[1], 2).await;
    for step in [
        "implement-milestone",
        "close-spec",
        "review",
        "review-milestone",
    ] {
        assert!(did.iter().any(|one| one == step), "{step}: {did:?}");
    }
    let launched = stand.goes_to_the_hand_off(office, &first, number + 1).await;
    assert_eq!(
        names(&launched.walks(&["at", "done"])),
        ["hand-off-milestone"]
    );
    let (next, list) = next_of(&launched, issue);
    assert_eq!(next, "M2");
    assert!(list.contains("closing: M2"), "{list}");
    assert_eq!(stand.left(office).await.len(), 1, "not before its hand-off");
    stand
        .reports_the_hand_off(&first, Some(&queue_of(issue, &next)))
        .await;
    until("the coordinator is told of M2", async || {
        stand.left(office).await.len() == 2
    })
    .await;

    let brief = format!(
        "Milestone M2 of {}/tasks.md on the default branch. part 2 works.",
        dir(issue)
    );
    let second = stand.queues(office, issue, "cart: M2", &brief).await;
    builds_the_milestone(stand, &second, 2, &[1, 2], 2).await;
    let launched = stand
        .goes_to_the_hand_off(office, &second, number + 2)
        .await;
    assert_eq!(
        names(&launched.walks(&["at", "done"])),
        ["hand-off-milestone"]
    );
    assert_eq!(next_of(&launched, issue).0, "none");
    stand.listener.github.issue_is("acme/a", issue, "closed");
    stand.reports_the_hand_off(&second, None).await;
    stand.nothing_left(office).await;
    stand.is_settled().await;
    assert_eq!(stand.left(office).await.len(), 2, "the issue is closed");
    [design, first, second]
}

/// US2.1 to US2.5, SC-001: a design with a failing review, two milestones and one closed issue; the next
/// milestone only after the hand-off of the one before.
#[tokio::test(flavor = "multi_thread")]
async fn a_feature_goes_as_a_design_and_two_milestones_to_one_closed_issue() {
    const ISSUE: u64 = 3141;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let [.., second] = a_feature_is_built(&stand, &office, ISSUE, 3241).await;
    assert_eq!(second.labels(&stand), ["flow:feature"]);
}

/// US2.9, US2.6: a small feature is a design and one milestone, which is the closing one; unbuilt work that
/// it finds becomes a further milestone, which closes in its place.
#[tokio::test(flavor = "multi_thread")]
async fn a_milestone_added_on_the_way_becomes_the_closing_one() {
    const ISSUE: u64 = 3142;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let design = Task::started(&stand, &office, ISSUE, &["flow:feature"]).await;
    let (_, next) = a_design_is_merged(&stand, &office, &design, 3251, 1).await;
    assert_eq!(next, "M1");
    let first = stand
        .queues(&office, ISSUE, "cart: M1", "Milestone M1, the closing one.")
        .await;
    // The check for unbuilt work finds a part, which becomes M2.
    builds_the_milestone(&stand, &first, 1, &[1], 2).await;
    let launched = stand.goes_to_the_hand_off(&office, &first, 3252).await;
    launched.walks(&["at", "done"]);
    let (next, list) = next_of(&launched, ISSUE);
    assert_eq!(next, "M2", "{list}");
    stand
        .reports_the_hand_off(&first, Some(&queue_of(ISSUE, &next)))
        .await;
    until("the coordinator is told of M2", async || {
        stand.left(&office).await.len() == 2
    })
    .await;
}

/// US2.3, FR-007: a design whose hand-off is given up leaves the coordinator the preset's text for it, which
/// has it take the milestone from the list.
#[tokio::test(flavor = "multi_thread")]
async fn a_design_whose_hand_off_is_given_up_tells_how_to_take_the_next_milestone() {
    const ISSUE: u64 = 3143;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = Task::started(&stand, &office, ISSUE, &["flow:feature"]).await;
    task.launched.asks(&["next"]);
    task.chooses_as(&stand, "design", "label", "feature", &[]);
    task.launched.walks(&["next"]);
    task.hands_in_the_plan(&stand).await;
    let done = json!({"outcome": "succeeded", "body": "nothing to change"});
    stand
        .worker_says(&task.row, "report_done", done)
        .await
        .unwrap();
    stand.is_asked(&task.row, 1).await;
    stand.passes(40).await;
    stand.is_asked(&task.row, 2).await;
    stand.passes(40).await;
    stand.nothing_left(&office).await;
    until("the coordinator is told", async || {
        !events(stand.dir(), &office.coordinator, GIVEN_UP)
            .await
            .is_empty()
    })
    .await;
    let told = events(stand.dir(), &office.coordinator, GIVEN_UP).await;
    let next = told[0]["next"].as_str().unwrap();
    for part in [
        "enqueue_task",
        "the first milestone in the task list on the default branch that is not merged",
    ] {
        assert!(next.contains(part), "{part}: {next}");
    }
}

/// US2.7, US2.8: a design whose pod is replaced goes on where it was, and an answer that is slow is taken up
/// by the step that asked, with what does not depend on it committed.
#[tokio::test(flavor = "multi_thread")]
async fn a_design_goes_on_after_a_new_pod_and_a_slow_answer() {
    const ISSUE: u64 = 3144;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = Task::started(&stand, &office, ISSUE, &["flow:feature"]).await;
    let at = stand.worktree(&task.row);
    task.launched.asks(&["next"]);
    task.chooses_as(&stand, "design", "label", "feature", &[]);
    task.launched.walks(&["next"]);
    task.hands_in_the_plan(&stand).await;
    task.launched.asks(&["at", "implement"]);
    let clarify = task.launched.walks_to("clarify");
    commits(&at, &format!("{}/spec.md", dir(ISSUE)), "# The cart\n");
    let ask = json!({"subject": "Which cart?", "body": "Two readings.", "options": ["one", "two"],
        "request_id": "design-1"});
    stand
        .worker_says(&task.row, "ask_coordinator", ask)
        .await
        .unwrap();

    stand.goes_away(&task.row).await;
    stand
        .listener
        .revive(task.row.instance.as_ref().unwrap())
        .await;
    stand
        .worker_when("it is back", |w| w.unlinked_since.is_none())
        .await;
    until("its session is resumed", async || {
        crate::structured::starts(&at) == 2
    })
    .await;
    let launched = Launched::last_in(&at);
    assert_eq!(launched.step().0, clarify);

    let answer = json!({"request_id": "design-1", "text": "one"});
    stand
        .call(&office, "answer_question", answer)
        .await
        .unwrap();
    launched.asks(&["answered"]);
    assert_eq!(launched.step().0, clarify);
    launched.asks(&["done", &clarify]);
    assert!(launched.step().0 != clarify);
    assert!(at.join(format!("{}/spec.md", dir(ISSUE))).is_file());
}
