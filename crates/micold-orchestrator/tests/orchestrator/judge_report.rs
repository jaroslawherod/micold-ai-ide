//! Whether the pull requests of a report are taken as the task's (#3061, plan *Design* 4), on both dialects:
//! what decides it, what a refusal leaves behind and what ends it.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use micold_core::coordination::message::{MessageStore as _, Outcome, PrRef};
use micold_core::coordination::pr_monitor::{Ci, CiReason, PrDetails, PrRead, PrState, Review};
use micold_core::coordination::task_steps::{
    FoundResult, HoldsNothing, Reader, StepKnown, StepOutcome, StepResult, StepsReport,
};
use micold_core::coordination::unit::StoredUnit;
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::protocol::messages::TaskFlowRef;
use micold_orchestrator::coordination::board::{
    record_plan, report_answer, reported_with, wall_ms,
};
use micold_orchestrator::coordination::board_store::AcceptedPr;
use micold_orchestrator::coordination::operations::judge_report::{
    self, one, refuse, run, Asked, Judgement, ReportFacts,
};
use micold_orchestrator::coordination::operations::{
    record_steps, report_done, report_not_ready, watch_pr,
};
use micold_orchestrator::coordination::pr_monitors_store::Registered;
use micold_orchestrator::coordination::pr_watch::{link_done, NamedPr, PrEnv, ProjectRepos};
use micold_orchestrator::coordination::task_flows_store::{FixedFlow, SqlTaskFlowsStore};
use micold_orchestrator::coordination::task_steps_store::{PrKey, SqlTaskStepsStore};
use serde_json::{json, Value};

use super::board::{each, report_ms, World};
use super::task_steps_store::of_the_flow_program;

const OLD: &str = "0ld0ld0ld0ld0ld0";
const NEW: &str = "1a2b3c4d5e6f7a8b";
const BOTH: [&str; 2] = ["check/1", "review/1"];

/// A flow with a check of the project's own and the default review.
fn flow() -> FixedFlow {
    let step = |action: &str, part: &str| {
        json!({"action": action, "column": "implement", "skipped": null, "steps": [
            {"id": format!("{action}/1"), "name": action, "kind": "command", "part": part}]})
    };
    with(json!([step("check", "replace"), step("review", "default")]))
}

fn with(actions: Value) -> FixedFlow {
    let mut bundle: Value =
        serde_json::from_str(&of_the_flow_program("bundles/1/bundle.json")).unwrap();
    bundle["actions"] = actions;
    FixedFlow {
        bundle: bundle.to_string(),
        ..FixedFlow::of_a_test()
    }
}

/// The report of a journal in which the steps `ids` passed for `commit` of both repositories.
fn passed(changes: u64, commit: &str, ids: &[&str]) -> String {
    let heads: BTreeMap<String, String> = ["a", "repo", "site"]
        .map(|label| (label.to_owned(), commit.to_owned()))
        .into();
    let result = || StepResult {
        result: StepOutcome::Passed,
        at: None,
        code: None,
        value: None,
        reason: None,
        cut: false,
        heads: Some(heads.clone()),
        clean: true,
        found: vec![FoundResult {
            result: StepOutcome::Passed,
            at: None,
            heads: heads.clone(),
            code: None,
            value: None,
            reason: None,
            cut: false,
        }],
    };
    let report = StepsReport {
        began: 1_000,
        changes,
        column: "implement".to_owned(),
        results: ids.iter().map(|&id| (id.to_owned(), result())).collect(),
        ..StepsReport::default()
    };
    report.write().unwrap()
}

/// What GitHub and the daemon say.
struct Facts {
    reads: Mutex<BTreeMap<PrKey, PrRead>>,
    steps: Mutex<Asked>,
    asked: AtomicUsize,
}

impl ReportFacts for Facts {
    fn read(&self, _: &str, prs: &[PrKey], _: Duration) -> Vec<PrRead> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let reads = self.reads.lock().unwrap();
        let none = PrRead::Unreadable(CiReason::NoAccess);
        let read = |pr| reads.get(pr).cloned().unwrap_or(none.clone());
        prs.iter().map(read).collect()
    }

    fn steps(&self, _: &str, _: &TaskFlowRef) -> Asked {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.steps.lock().unwrap().clone()
    }
}

/// A task in IMPLEMENT whose worker runs on `d1` by [`flow`].
struct Reporter {
    w: World,
    facts: Facts,
    task: String,
    unit: StoredUnit,
}

impl Reporter {
    fn new(w: World) -> Self {
        Self::by(w, flow())
    }

    fn by(w: World, flow: FixedFlow) -> Self {
        let task = w.add("a", "one", None);
        let unit = w.start_by(&task, flow);
        record_plan(&w.env(), &unit, "do it").unwrap();
        let unit = w.units.units().unwrap().remove(0);
        let facts = Facts {
            reads: Mutex::default(),
            steps: Mutex::new(Asked::Steps(passed(1, NEW, &BOTH))),
            asked: AtomicUsize::new(0),
        };
        Self {
            w,
            facts,
            task,
            unit,
        }
    }

    fn prs(&self) -> PrEnv<'_> {
        PrEnv {
            prs: &self.w.prs,
            messages: &self.w.messages,
            units: &*self.w.units,
            now: self.w.now,
            facts: &self.facts,
        }
    }

    /// The daemon says that `ids` passed for `commit`.
    fn tells(&self, commit: &str, ids: &[&str]) {
        self.says(Asked::Steps(passed(1, commit, ids)));
    }

    fn says(&self, asked: Asked) {
        *self.facts.steps.lock().unwrap() = asked;
    }

    /// The steps that were told before are stored.
    fn stored(&self, changes: u64, commit: &str, ids: &[&str]) {
        let store = SqlTaskStepsStore::new(self.w.db.clone(), Default::default());
        let flows = SqlTaskFlowsStore::new(self.w.db.clone(), Default::default());
        let flow = flows.handed(&self.task).unwrap().unwrap().flow;
        let steps = passed(changes, commit, ids);
        assert!(record_steps::run(&self.w.env(), &store, "d1", &flow, &steps).unwrap());
    }

    /// GitHub has `pr` at `head`, in `state` and of `branch`, or of the task's one.
    fn is(&self, pr: &PrKey, head: &str, state: PrState, branch: Option<&str>) {
        let own = self.unit.record.worktree.as_str();
        let read = PrRead::Read {
            state,
            ci: Ci::Pending,
            failing_checks: vec![],
            review: Review::None,
            head: Some(head.to_owned()),
            branch: Some(branch.unwrap_or(own).to_owned()),
            url: None,
            details: Box::<PrDetails>::default(),
        };
        self.facts.reads.lock().unwrap().insert(pr.clone(), read);
    }

    fn is_open(&self, pr: &PrKey, head: &str) {
        self.is(pr, head, PrState::Open, None);
    }

    fn judged(&self, prs: &[PrKey]) -> Result<Judgement, String> {
        run(&self.prs(), &self.w.env(), &self.unit, prs).map_err(|e| e.code)
    }

    /// The worker reports `pr` as `report_pr` does: the refusal, or that it was accepted.
    fn reports(&self, pr: &PrKey) -> Result<(), (String, String)> {
        let said = |e: micold_core::platform::protocol::messages::CoordinatorCallError| {
            (e.code, e.message)
        };
        let env = self.w.env();
        let accepted = one(&self.prs(), &env, &self.unit, pr, Reader::Worker).map_err(said)?;
        self.takes(pr, &accepted).map_err(said)
    }

    fn takes(
        &self,
        pr: &PrKey,
        accepted: &[AcceptedPr],
    ) -> Result<(), micold_core::platform::protocol::messages::CoordinatorCallError> {
        let id = self.unit.record.id.as_str();
        let linked = self
            .w
            .prs
            .register("c1", "a", &pr.0, pr.1, Some(id), self.w.now);
        assert!(matches!(linked, Ok(Registered::Monitor(_))));
        reported_with(&self.w.env(), id, report_ms(), accepted).map(drop)
    }

    /// The report of `pr` is refused; the text.
    fn is_refused(&self, pr: &PrKey) -> String {
        let (code, text) = self.reports(pr).unwrap_err();
        assert_eq!(code, "steps_missing", "{text}");
        text
    }

    /// The coordinator watches `pr` for the task as `watch_pr` does: the refusal, or that it was accepted.
    fn is_watched(&self, pr: &PrKey) -> Result<(), (String, String)> {
        let project_of = |_: &str| {
            Some(ProjectRepos {
                identity: "a".to_owned(),
                name: "a".to_owned(),
                labels: vec!["a".to_owned()],
            })
        };
        let named = NamedPr {
            project: "a",
            repository: Some(&pr.0),
            number: pr.1,
        };
        let (prs, env) = (self.prs(), self.w.env());
        let (own, task) = (["a".to_owned()], Some(self.task.as_str()));
        let said = watch_pr::run(&prs, &env, "c1", &own, &project_of, &named, task);
        let (_, unit, accepted) = said.map_err(|e| (e.code, e.message))?;
        let taken = reported_with(&env, &unit.unwrap(), report_ms(), &accepted);
        taken.map(drop).map_err(|e| (e.code, e.message))
    }

    /// The worker calls `report_done` with `prs`, as the call is served: the answer's `prs`, or its refusal.
    fn is_done(&self, outcome: Outcome, prs: &[PrRef]) -> Result<Vec<Value>, String> {
        let judged = self.is_stored(outcome, prs)?;
        let links = link_done(&self.prs(), &self.unit, prs, &judged);
        if links.iter().any(|one| one["pr_link"] == "linked") {
            let id = self.unit.record.id.as_str();
            reported_with(&self.w.env(), id, report_ms(), &judged.accepted).map_err(|e| e.code)?;
        }
        Ok(links)
    }

    /// The part of [`Self::is_done`] before its links.
    fn is_stored(&self, outcome: Outcome, prs: &[PrRef]) -> Result<Judgement, String> {
        let (env, prs_env) = (self.w.env(), self.prs());
        let judged = report_done::judge(&prs_env, &env, &self.unit, outcome, prs);
        let judged = judged.map_err(|e| e.code)?;
        let report = report_done::Report {
            request_id: "r1".to_owned(),
            outcome,
            body: "",
            prs: prs.to_vec(),
        };
        report_done::run(&env, &self.unit, "s", report).map_err(|e| e.code)?;
        Ok(judged)
    }

    /// The numbers of the refusals that stand, as `list_queue` has them.
    fn standing(&self) -> Vec<u64> {
        let listed = self.w.call("c1", "list_queue", json!({})).unwrap();
        let refused = listed["tasks"][0]["refused_reports"].as_array().unwrap();
        refused
            .iter()
            .map(|r| r["number"].as_u64().unwrap())
            .collect()
    }

    fn phase(&self) -> String {
        self.w.advance();
        self.w.phase(&self.task)
    }

    fn links(&self) -> Vec<bool> {
        let links = self.w.prs.links().unwrap();
        links.iter().map(|l| l.only_monitored).collect()
    }

    /// The poller reads `number` now.
    fn polled(&self, number: u64, state: PrState) {
        let all = self.w.prs.list(None).unwrap();
        let monitor = all.iter().find(|m| m.number == number).unwrap();
        // Later than the read for the report.
        report_ms();
        self.w.read(&monitor.id, state, Ci::Pending);
    }
}

fn repo(number: u64) -> PrKey {
    ("repo".to_owned(), number)
}

fn site(number: u64) -> PrKey {
    ("site".to_owned(), number)
}

/// `pr` of `project` as a `report_done` names it.
fn named(project: &str, pr: PrKey) -> PrRef {
    PrRef {
        project: project.to_owned(),
        repository: pr.0,
        number: pr.1,
    }
}

/// The seven rules, the first that holds.
#[test]
fn what_decides_a_report() {
    each(|w| {
        let one = Reporter::new(w);
        let pr = [repo(5)];
        let verdict = || one.judged(&pr).map(|j| (j.accepted.len(), j.refused.len()));
        let (accept, refuse) = (Ok((1, 0)), Ok((0, 1)));
        let unread = |code: &str| Err(code.to_owned());

        // GitHub does not say the commit.
        one.tells(NEW, &[]);
        assert_eq!(verdict(), unread("pr_commit_unread"));
        for cannot in [Asked::TooOld, Asked::CannotTell] {
            one.says(cannot.clone());
            assert_eq!(verdict(), accept, "{cannot:?}");
        }
        one.is_open(&pr[0], NEW);
        for cannot in [Asked::TooOld, Asked::CannotTell] {
            one.says(cannot);
            assert_eq!(one.judged(&pr).unwrap().accepted[0].commit, NEW);
        }
        one.tells(NEW, &["check/1"]);
        assert_eq!(verdict(), refuse, "it is not stored yet, and counts");
        one.tells(NEW, &BOTH);
        assert_eq!(verdict(), accept);
        one.tells(OLD, &BOTH);
        let judged = one.judged(&pr).unwrap();
        let missing = &judged.refused[0].missing;
        assert_eq!(missing.len(), 2);
        assert!(
            matches!(&missing[0].known, StepKnown::OtherCommit { commit: Some(c), .. } if c == OLD)
        );

        // Without an answer nothing is known, and with no link what was told last can only accept.
        for asked in [Asked::NoAnswer, Asked::NotLinked] {
            one.says(asked.clone());
            assert_eq!(verdict(), unread("steps_unread"), "{asked:?} without a row");
        }
        one.stored(1, NEW, &["check/1"]);
        for asked in [Asked::NoAnswer, Asked::NotLinked] {
            one.says(asked.clone());
            assert_eq!(verdict(), unread("steps_unread"), "{asked:?}, one missing");
        }
        one.stored(2, NEW, &BOTH);
        one.says(Asked::NoAnswer);
        assert_eq!(verdict(), unread("steps_unread"));
        one.says(Asked::NotLinked);
        assert_eq!(verdict(), accept);

        // An answer that a push overtook.
        one.tells(NEW, &[]);
        assert_eq!(verdict(), accept);
    });
}

#[test]
fn a_task_that_needs_no_step_is_not_asked_about() {
    each(|w| {
        let skipped =
            json!([{"action": "review", "column": "implement", "skipped": "no", "steps": []}]);
        let one = Reporter::by(w, with(skipped));
        one.says(Asked::NoAnswer);
        assert_eq!(one.judged(&[repo(5)]).unwrap().accepted.len(), 1);
        assert_eq!(one.facts.asked.load(Ordering::SeqCst), 0);
    });
}

#[test]
fn a_repeated_report_of_the_same_commit_stays_accepted() {
    each(|w| {
        let one = Reporter::new(w);
        one.is_open(&repo(5), NEW);
        one.reports(&repo(5)).unwrap();
        assert_eq!(one.phase(), "ci");
        one.says(Asked::NoAnswer);
        one.reports(&repo(5)).unwrap();
        one.is_open(&repo(5), "another");
        assert_eq!(one.reports(&repo(5)).unwrap_err().0, "steps_unread");
        assert!(one.standing().is_empty());
    });
}

/// FR-007: it is only monitored, and the task stays until the same report is accepted.
#[test]
fn a_refused_report_only_monitors_and_holds_its_task() {
    each(|w| {
        let one = Reporter::new(w);
        one.is_open(&repo(5), NEW);
        one.tells(NEW, &["check/1"]);
        let text = one.is_refused(&repo(5));
        for part in ["repo#5", "review/1", "stays in IMPLEMENT"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert_eq!((one.standing(), one.links()), (vec![5], vec![true]));
        one.polled(5, PrState::Open);
        assert_eq!(one.phase(), "implement");
        one.tells(NEW, &BOTH);
        one.reports(&repo(5)).unwrap();
        assert_eq!((one.standing(), one.links()), (vec![], vec![false]));
        assert_eq!(one.phase(), "ci");
    });
}

/// Scenario 14: the other one is accepted and named what is still missing; it takes effect by itself.
#[test]
fn an_accepted_report_waits_for_the_refused_one_of_the_other_repository() {
    each(|w| {
        let one = Reporter::new(w);
        one.is_open(&site(7), OLD);
        one.is_open(&repo(5), NEW);
        one.is_refused(&site(7));
        one.reports(&repo(5)).unwrap();
        assert_eq!(
            (one.phase().as_str(), one.standing()),
            ("implement", vec![7])
        );
        let id = one.unit.record.id.as_str();
        let answer = report_answer(&one.w.env(), id).unwrap().unwrap();
        let next = answer["next"].as_str().unwrap();
        assert!(
            next.contains("site#7") && next.contains("review/1"),
            "{next}"
        );
        // The accepted one is merged on GitHub: that ends nothing past the refused one.
        one.polled(5, PrState::Merged);
        assert_eq!(one.phase(), "implement");
        one.polled(7, PrState::Closed);
        assert_eq!((one.phase().as_str(), one.standing()), ("handoff", vec![]));
    });
}

/// FR-016: a newer accepted one of its repository ends it, whichever was reported first.
#[test]
fn a_newer_accepted_pull_request_of_the_repository_ends_a_refusal() {
    each(|w| {
        let one = Reporter::new(w);
        for number in [5, 9] {
            one.is_open(&repo(number), if number == 5 { OLD } else { NEW });
        }
        one.is_refused(&repo(5));
        one.reports(&repo(9)).unwrap();
        let id = one.unit.record.id.as_str();
        let answer = report_answer(&one.w.env(), id).unwrap().unwrap();
        assert!(
            !answer["next"].as_str().unwrap().contains("repo#5"),
            "{answer}"
        );
        assert!(one.standing().is_empty());
        let text = one.is_refused(&repo(5));
        assert!(text.contains("older than repo#9"), "{text}");
        assert!(one.standing().is_empty());
        assert_eq!(one.phase(), "ci");
    });
}

/// FR-016: one that was closed before it was refused, and opened again, stands until a later read.
#[test]
fn only_a_later_read_of_the_end_of_a_pull_request_ends_its_refusal() {
    each(|w| {
        let one = Reporter::new(w);
        let id = one.unit.record.id.as_str();
        one.w.prs.monitor_only("c1", "a", "repo", 5, id, 1).unwrap();
        one.polled(5, PrState::Closed);
        let monitor = one.w.prs.list(None).unwrap().remove(0).id;
        one.w.prs.end(&monitor, 2).unwrap();
        report_ms();
        one.is_open(&repo(5), OLD);
        one.is_refused(&repo(5));
        assert_eq!(
            (one.phase().as_str(), one.standing()),
            ("implement", vec![5])
        );
        // Its monitor ends with the read that says that it is closed.
        report_ms();
        let open = one.w.prs.open().unwrap().remove(0).id;
        one.w.read(&open, PrState::Closed, Ci::None);
        one.w.prs.end(&open, 3).unwrap();
        one.phase();
        assert!(one.standing().is_empty());
    });
}

#[test]
fn a_task_that_goes_back_to_todo_has_no_refusal() {
    each(|w| {
        // One without a plan yet: nothing judges its phase here.
        let task = w.add("a", "one", None);
        w.start_by(&task, flow());
        let unit = w.units.units().unwrap().remove(0);
        let facts = Facts {
            reads: Mutex::default(),
            steps: Mutex::new(Asked::Steps(passed(1, NEW, &BOTH))),
            asked: AtomicUsize::new(0),
        };
        let two = Reporter {
            w,
            facts,
            task,
            unit,
        };
        two.is_open(&repo(5), OLD);
        let mut judged = two.judged(&[repo(5)]).unwrap();
        let env = two.w.env();
        refuse(&two.prs(), &env, &two.unit, &mut judged.refused).unwrap();
        assert_eq!(judged.refused[0].holds_nothing, None);
        report_not_ready::run(&env, &two.unit, vec!["a goal".to_owned()]).unwrap();
        let listed = two.w.call("c1", "list_queue", json!({})).unwrap();
        let tasks = listed["tasks"].as_array().unwrap().iter();
        assert!(
            tasks.clone().all(|t| t["refused_reports"] == json!([])),
            "{listed}"
        );
    });
}

/// The edge case *A wrong number*: nothing of a pull request that is not the task's is kept.
#[test]
fn a_pull_request_that_is_not_the_tasks_leaves_nothing() {
    each(|w| {
        let one = Reporter::new(w);
        one.is(&repo(8), OLD, PrState::Open, Some("somebody-elses"));
        let text = one.is_refused(&repo(8));
        assert!(text.contains("If the number is wrong"), "{text}");
        assert!(one.w.prs.list(None).unwrap().is_empty());
        assert!(one.standing().is_empty());

        // One that another coordinator watches is not judged.
        one.w.prs.register("c2", "a", "repo", 9, None, 1).unwrap();
        one.is_open(&repo(9), OLD);
        assert_eq!(one.judged(&[repo(9)]), Ok(Judgement::default()));

        // Accepted once, it is the task's whatever its branch is.
        one.is(&repo(8), NEW, PrState::Open, Some("somebody-elses"));
        one.reports(&repo(8)).unwrap();
        one.is(&repo(8), OLD, PrState::Open, Some("somebody-elses"));
        assert!(!one.is_refused(&repo(8)).contains("holds up nothing"));
        assert_eq!((one.standing(), one.links()), (vec![8], vec![false]));
    });
}

#[test]
fn a_merged_or_closed_one_is_monitored_and_holds_nothing() {
    each(|w| {
        let one = Reporter::new(w);
        for (number, state, word) in [
            (5, PrState::Merged, "is merged"),
            (6, PrState::Closed, "is closed"),
        ] {
            one.is(&repo(number), OLD, state, None);
            let text = one.is_refused(&repo(number));
            assert!(
                text.contains(word) && text.contains("holds up nothing"),
                "{text}"
            );
        }
        assert_eq!((one.standing(), one.links()), (vec![], vec![true, true]));
    });
}

/// `report_done`: the accepted ones are linked, the refused ones named; one that is unread stores nothing.
#[test]
fn a_success_is_stored_with_its_refused_pull_requests_named() {
    each(|w| {
        let one = Reporter::new(w);
        let all = [
            named("a", repo(5)),
            named("a", site(7)),
            named("b", repo(5)),
            named("a", site(8)),
        ];
        one.is_open(&repo(5), NEW);
        one.is_open(&site(7), OLD);
        let (prs, env) = (one.prs(), one.w.env());
        let judge = || report_done::judge(&prs, &env, &one.unit, Outcome::Succeeded, &all);
        assert_eq!(judge().unwrap_err().code, "pr_commit_unread");
        assert!(
            one.standing().is_empty() && one.links().is_empty(),
            "nothing is stored"
        );

        one.is(&site(8), OLD, PrState::Open, Some("another"));
        let judged = judge().unwrap();
        let links = link_done(&prs, &one.unit, &all, &judged);
        let said: Vec<&str> = links
            .iter()
            .map(|l| l["pr_link"].as_str().unwrap())
            .collect();
        assert_eq!(said, ["linked", "refused", "not_linked", "refused"]);
        assert_eq!(links[1]["missing"].as_array().unwrap().len(), 2);
        assert!(links[1]["next"].as_str().unwrap().contains("report_pr"));
        assert!(links[3]["next"]
            .as_str()
            .unwrap()
            .contains("holds up nothing"));
        assert_eq!(one.standing(), [7]);

        let report = report_done::Report {
            request_id: "r1".to_owned(),
            outcome: Outcome::Succeeded,
            body: "",
            prs: all.to_vec(),
        };
        report_done::run(&env, &one.unit, "s", report).unwrap();
        let id = one.unit.record.id.as_str();
        reported_with(&env, id, wall_ms(), &judged.accepted).unwrap();
        assert_eq!(
            one.phase(),
            "implement",
            "it does not end past the refused one"
        );
        one.is_open(&site(7), NEW);
        one.reports(&site(7)).unwrap();
        assert_eq!(one.phase(), "ci");
        assert_eq!(judge().unwrap().refused.len(), 1, "the same call again");
        assert!(one.standing().is_empty());
        assert_eq!(
            judged.refused[1].holds_nothing,
            Some(HoldsNothing::OtherBranch {
                branches: vec![one.unit.record.worktree.clone()],
            })
        );
    });
}

/// FR-016: a success whose pull requests were all refused counts once the last of them is closed or merged, and not
/// while one is open.
#[test]
fn a_success_counts_once_its_refused_pull_requests_are_over() {
    for state in [PrState::Closed, PrState::Merged] {
        each(|w| {
            let one = Reporter::new(w);
            one.is_open(&repo(5), OLD);
            one.is_open(&site(7), OLD);
            let all = [
                named("a", repo(5)),
                named("a", site(7)),
                named("b", repo(5)),
            ];
            let said = one.is_done(Outcome::Succeeded, &all).unwrap();
            assert_eq!(said[0]["pr_link"], "refused");
            assert_eq!(
                (one.standing(), one.phase()),
                (vec![5, 7], "implement".to_owned())
            );
            one.polled(5, state);
            assert_eq!(
                (one.phase(), one.standing()),
                ("implement".to_owned(), vec![7])
            );
            one.polled(7, state);
            assert_eq!(one.phase(), "handoff");
        });
    }
}

/// FR-016: one that was closed by the time of the report holds nothing up. One of another branch is not watched, so
/// what became of it is not asked.
#[test]
fn a_success_counts_when_its_pull_request_was_closed_before() {
    each(|mut w| {
        w.now += 100;
        let mut one = Reporter::new(w);
        one.is(&repo(5), OLD, PrState::Closed, None);
        one.is(&site(8), OLD, PrState::Open, Some("another"));
        let all = [named("a", repo(5)), named("a", site(8))];
        let said = one.is_done(Outcome::Succeeded, &all).unwrap();
        assert!(said[0]["next"].as_str().unwrap().contains("is closed"));
        assert_eq!(one.phase(), "implement", "the poller did not read it yet");
        one.polled(5, PrState::Closed);
        assert_eq!(
            one.phase(),
            "implement",
            "the other one may still be linked"
        );
        one.w.now += 60;
        assert_eq!(one.phase(), "handoff");
    });
}

/// Edge case "a wrong number": one of another branch holds nothing up, also when a success names no other. The worker
/// has the time of a call to report the right one.
#[test]
fn a_success_that_names_only_another_branch_counts_too() {
    for (right, ends) in [(false, "handoff"), (true, "ci")] {
        each(|w| {
            let mut one = Reporter::new(w);
            one.is(&site(8), OLD, PrState::Open, Some("another"));
            let said = one.is_done(Outcome::Succeeded, &[named("a", site(8))]);
            let said = said.unwrap();
            assert_eq!(said[0]["pr_link"], "refused");
            assert!(said[0]["next"].as_str().unwrap().contains("right one"));
            assert!(one.standing().is_empty() && one.links().is_empty());
            assert_eq!(one.phase(), "implement", "the right one may follow");
            if right {
                one.is_open(&repo(5), NEW);
                one.reports(&repo(5)).unwrap();
            }
            one.w.now += 60;
            assert_eq!(one.phase(), ends);
        });
    }
}

/// A success of which it is not known what became of its pull request ends nothing: the runtime stopped between it and
/// its links, and the worker calls again.
#[test]
fn a_success_without_its_links_waits_for_them() {
    each(|w| {
        let mut one = Reporter::new(w);
        one.is_open(&repo(5), NEW);
        let all = [named("a", repo(5))];
        one.is_stored(Outcome::Succeeded, &all).unwrap();
        one.w.now += 60;
        assert_eq!(one.phase(), "implement");
        let said = one.is_done(Outcome::Succeeded, &all).unwrap();
        assert_eq!(said[0]["pr_link"], "linked");
        assert_eq!(one.phase(), "ci");
    });
}

/// FR-011: a worker that gives up is heard although nobody can say whether its pull request has its steps.
#[test]
fn a_failure_is_stored_also_when_its_pull_request_cannot_be_judged() {
    each(|w| {
        let one = Reporter::new(w);
        one.is_open(&site(7), NEW);
        let all = [named("a", repo(5)), named("a", site(7))];
        assert_eq!(
            one.is_done(Outcome::Succeeded, &all).unwrap_err(),
            "pr_commit_unread"
        );
        let done = || {
            let stored = one.w.messages.list("c1").unwrap().into_iter();
            stored.rev().find_map(|(m, _)| m.message.outcome)
        };
        assert_eq!(done(), None, "nothing is stored");
        for (asked, code, linked) in [
            (Asked::NoAnswer, "steps_unread", "not_linked"),
            (
                Asked::Steps(passed(1, NEW, &BOTH)),
                "pr_commit_unread",
                "linked",
            ),
        ] {
            one.says(asked);
            let said = one.is_done(Outcome::Failed, &all).unwrap();
            assert_eq!(
                (&said[0]["pr_link"], &said[1]["pr_link"]),
                (&json!("not_linked"), &json!(linked))
            );
            let mut unread = said.iter().rev().filter_map(|one| one["next"].as_str());
            assert!(unread.next().unwrap().contains(code), "{said:?}");
            assert_eq!(done(), Some(Outcome::Failed));
            assert!(one.standing().is_empty());
        }
        assert_eq!(one.links(), [false], "the one that was read");
    });
}

/// FR-016: of two reports of a pull request at the same time the later judged one counts, whichever is stored last.
#[test]
fn a_report_that_is_stored_late_does_not_undo_a_later_judged_one() {
    each(|w| {
        let one = Reporter::new(w);
        let (prs, env) = (one.prs(), one.w.env());
        let judged = |head: &str, ids: &[&str]| {
            one.is_open(&repo(5), head);
            one.tells(NEW, ids);
            // The next one is judged later.
            report_ms();
            one.judged(&[repo(5)]).unwrap()
        };
        let keep = |mut judged: Judgement| {
            refuse(&prs, &env, &one.unit, &mut judged.refused).unwrap();
        };
        let old = judged(OLD, &BOTH);
        let lacks = judged(NEW, &["check/1"]);
        let has = judged(NEW, &BOTH);
        let newer = judged(OLD, &BOTH);
        one.takes(&repo(5), &has.accepted).unwrap();
        for late in [lacks, old] {
            keep(late);
            assert!(one.standing().is_empty());
        }
        keep(newer);
        assert_eq!(one.standing(), [5]);
        one.takes(&repo(5), &has.accepted).unwrap();
        assert_eq!(one.standing(), [5], "it was judged before");
        one.is_open(&repo(5), NEW);
        one.reports(&repo(5)).unwrap();
        assert!(one.standing().is_empty());
    });
}

/// FR-006, FR-009, FR-010: a coordinator's `watch_pr` for a task is judged as its worker's report, in its own words. Without the
/// worker's daemon, stored steps can prove that all passed, and nothing else.
#[test]
fn a_pull_request_watched_for_a_task_needs_its_steps_too() {
    each(|w| {
        let one = Reporter::new(w);
        // The repository of the unit itself.
        let own = ("a".to_owned(), 5);
        one.is_open(&own, NEW);
        one.tells(NEW, &["check/1"]);
        let (code, text) = one.is_watched(&own).unwrap_err();
        assert_eq!(code, "steps_missing", "{text}");
        for part in ["review/1 (review): never ran", "close_unit"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("ask_coordinator"), "{text}");
        assert_eq!((one.standing(), one.links()), (vec![5], vec![true]));

        one.says(Asked::NotLinked);
        let code = || one.is_watched(&own).unwrap_err().0;
        assert_eq!(code(), "steps_unread", "nothing is stored");
        one.stored(1, NEW, &["check/1"]);
        assert_eq!(code(), "steps_unread", "one is missing by what is stored");
        assert_eq!(one.standing(), [5]);
        one.stored(2, NEW, &BOTH);
        one.is_watched(&own).unwrap();
        assert_eq!((one.standing(), one.links()), (vec![], vec![false]));
        assert_eq!(one.phase(), "ci");
    });
}

/// FR-007: a task that came back for its checks and has a refused report too. The other one reported unchanged is refused
/// for the checks, and that takes neither its report nor the refusal back.
#[test]
fn a_returned_task_keeps_its_report_and_its_refusal_when_nothing_was_fixed() {
    each(|w| {
        let one = Reporter::new(w);
        one.is_open(&repo(5), NEW);
        one.is_open(&site(7), OLD);
        one.reports(&repo(5)).unwrap();
        assert_eq!(one.phase(), "ci");
        let monitor = one.w.prs.list(None).unwrap().remove(0);
        report_ms();
        one.w
            .read_at(&monitor.id, NEW, "1", PrState::Open, Ci::Failing);
        assert_eq!(one.phase(), "implement");
        one.is_refused(&site(7));
        // The read made for the report shows the same failure.
        let env = one.w.env();
        let accepted = judge_report::one(&one.prs(), &env, &one.unit, &repo(5), Reader::Worker);
        let at = wall_ms();
        let failed = PrDetails {
            checks_key: "1".to_owned(),
            ..PrDetails::default()
        };
        one.w.store_read(&monitor.id, failed, NEW, Ci::Failing);
        let id = one.unit.record.id.as_str();
        let refused = reported_with(&env, id, at, &accepted.unwrap()).unwrap_err();
        assert_eq!(refused.code, "checks_still_failed");
        assert_eq!(one.standing(), [7]);
        assert_eq!(one.phase(), "implement");
        // Green once more, the same commit needs no step again, and the task waits for the refused one alone.
        one.tells(NEW, &[]);
        one.reports(&repo(5)).unwrap();
        report_ms();
        one.w
            .read_at(&monitor.id, NEW, "2", PrState::Open, Ci::Passing);
        assert_eq!(one.phase(), "implement");
        one.polled(7, PrState::Closed);
        assert_ne!(one.phase(), "implement");
    });
}

/// Scenario 13: each of several pull requests in a row needs the steps for its own commit.
#[test]
fn each_of_several_pull_requests_needs_the_steps_for_its_commit() {
    each(|w| {
        let one = Reporter::new(w);
        one.is_open(&repo(5), OLD);
        one.tells(OLD, &BOTH);
        one.reports(&repo(5)).unwrap();
        assert_eq!(one.phase(), "ci");
        one.is_open(&repo(6), NEW);
        let text = one.is_refused(&repo(6));
        assert!(
            text.contains("repo#6") && text.contains(&OLD[..12]),
            "{text}"
        );
        assert_eq!(one.phase(), "ci", "in CI a refusal holds nothing");
        one.tells(NEW, &BOTH);
        one.reports(&repo(6)).unwrap();
        assert!(one.standing().is_empty());
    });
}
