//! The approval gate over the SQL stores of both dialects (#2814 M3, T044 and T045).

use micold_core::orchestrator::board::{
    DecidedPr, DecisionKind, MoveCause, Phase, PrResult, Ready,
};
use micold_core::orchestrator::pr_monitor::{Ci, PrDetails, PrState};
use micold_daemon::orchestrator::board::Projects;
use micold_daemon::orchestrator::db::board::{Advanced, Loaded, Reads};
use micold_daemon::orchestrator::db::decisions::{DecideRefusal, NewDecision, StoredDecision};

use micold_core::orchestrator::UnitStore;

use super::board::{each, World};

fn by(kind: DecisionKind, user: &str, head: &str) -> NewDecision {
    NewDecision {
        id: uuid::Uuid::new_v4().to_string(),
        kind,
        by: (kind != DecisionKind::Auto).then(|| (user.to_owned(), user.to_uppercase())),
        note: (!kind.merges()).then(|| "do it over".to_owned()),
        heads: vec![("repo".to_owned(), 12, head.to_owned())],
    }
}

impl World {
    /// A task in REVIEW/SHIP with pull request 12 at `h1`, and its monitor.
    fn in_review(&self) -> (String, String) {
        let task = self.add("a", "one", None);
        self.planned(&task);
        let monitor = self.report(&task, 12);
        self.read_at(&monitor, "h1", "", PrState::Open, Ci::Passing);
        assert_eq!(self.phase(&task), "review_ship");
        (task, monitor)
    }

    fn change<R>(&self, f: impl FnOnce(&mut Loaded) -> R) -> (R, Advanced) {
        self.change_at(self.now, f)
    }

    fn change_at<R>(&self, now: i64, f: impl FnOnce(&mut Loaded) -> R) -> (R, Advanced) {
        let projects = Projects::default();
        let reads = Reads {
            units: &self.units.units().unwrap(),
            selections: &projects.selections,
            registry: None,
            removed: None,
            lost: None,
            now,
        };
        self.queue.change(reads, f).unwrap()
    }

    fn decide(&self, task: &str, new: NewDecision) -> Result<(), DecideRefusal> {
        self.change(|b| b.decide(task, new, self.now)).0
    }

    fn decisions(&self, task: &str) -> Vec<StoredDecision> {
        let board = self.queue.board(&[]).unwrap();
        board.decisions(task).cloned().collect()
    }
}

#[test]
fn the_first_decision_wins_and_only_for_the_commits_the_user_saw() {
    each(|w| {
        let (task, _) = w.in_review();
        let other = w.decide(&task, by(DecisionKind::Approve, "ann", "h0"));
        assert_eq!(other, Err(DecideRefusal::HeadsChanged));
        let mut none = by(DecisionKind::Approve, "ann", "h1");
        none.heads.clear();
        assert_eq!(w.decide(&task, none), Err(DecideRefusal::HeadsChanged));
        assert_eq!(w.decisions(&task), vec![]);

        w.decide(&task, by(DecisionKind::Approve, "ann", "h1"))
            .unwrap();
        assert_eq!(
            w.decide(&task, by(DecisionKind::RejectClose, "bob", "h1")),
            Err(DecideRefusal::AlreadyDecided {
                kind: DecisionKind::Approve,
                by: Some("ANN".to_owned()),
            })
        );
        let held = w.decisions(&task);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].by, Some(("ann".to_owned(), "ANN".to_owned())));
        assert!(held[0].decision.open);
        assert_eq!(w.phase(&task), "review_ship");

        let todo = w.add("a", "two", None);
        assert_eq!(
            w.decide(&todo, by(DecisionKind::Approve, "ann", "h1")),
            Err(DecideRefusal::NotInReview)
        );
        assert_eq!(
            w.decide("none", by(DecisionKind::Approve, "ann", "h1")),
            Err(DecideRefusal::NotFound)
        );
    });
}

#[test]
fn a_new_commit_voids_the_approval_and_keeps_its_results() {
    each(|w| {
        let (task, monitor) = w.in_review();
        w.decide(&task, by(DecisionKind::Approve, "ann", "h1"))
            .unwrap();
        w.change(|b| {
            b.edit_decision(&task, |d| {
                d.decision.heads[0].result = Some(PrResult::Refused);
            })
        });
        w.read_at(&monitor, "h2", "", PrState::Open, Ci::Pending);
        assert_eq!(w.phase(&task), "ci");
        let held = w.decisions(&task);
        assert_eq!(held[0].void.map(|(_, c)| c), Some(MoveCause::NewHead));
        assert_eq!(held[0].decision.heads[0].result, Some(PrResult::Refused));
        // It needs a new approval.
        w.read_at(&monitor, "h2", "", PrState::Open, Ci::Passing);
        assert_eq!(w.phase(&task), "review_ship");
        w.decide(&task, by(DecisionKind::Approve, "ann", "h2"))
            .unwrap();
        let open: Vec<bool> = w.decisions(&task).iter().map(|d| d.decision.open).collect();
        assert_eq!(open.iter().filter(|o| **o).count(), 1);
    });
}

#[test]
fn nothing_moves_or_voids_an_item_while_its_merge_is_under_way() {
    each(|w| {
        let (task, monitor) = w.in_review();
        w.decide(&task, by(DecisionKind::Approve, "ann", "h1"))
            .unwrap();
        w.change(|b| b.edit_decision(&task, |d| d.merging = Some((w.now, "repo#12".to_owned()))));
        w.read_at(&monitor, "h1", "t1", PrState::Open, Ci::Failing);
        assert_eq!(w.phase(&task), "review_ship");
        assert_eq!(w.decisions(&task)[0].void, None);
        // What was held applies when the request is over.
        w.change(|b| b.edit_decision(&task, |d| d.merging = None));
        assert_eq!(w.phase(&task), "implement");
        assert_eq!(
            w.decisions(&task)[0].void.map(|(_, c)| c),
            Some(MoveCause::ChecksFailed)
        );
    });
}

#[test]
fn a_users_decision_takes_the_place_of_an_automatic_one_without_a_claim() {
    each(|w| {
        let (task, _) = w.in_review();
        w.decide(&task, by(DecisionKind::Auto, "", "h1")).unwrap();
        w.change(|b| b.edit_decision(&task, |d| d.merging = Some((w.now, "repo#12".to_owned()))));
        assert_eq!(
            w.decide(&task, by(DecisionKind::Changes, "ann", "h1")),
            Err(DecideRefusal::AlreadyDecided {
                kind: DecisionKind::Auto,
                by: None,
            })
        );
        w.change(|b| b.edit_decision(&task, |d| d.merging = None));
        w.decide(&task, by(DecisionKind::Changes, "ann", "h1"))
            .unwrap();
        assert_eq!(w.phase(&task), "implement");
        assert!(w.decisions(&task).iter().all(|d| !d.decision.open));
    });
}

#[test]
fn a_rejected_item_ends_or_starts_over_with_its_plan_and_the_note() {
    each(|w| {
        let (task, _) = w.in_review();
        w.decide(&task, by(DecisionKind::RejectClose, "ann", "h1"))
            .unwrap();
        assert_eq!(w.phase(&task), "rejected");
        assert!(w.decisions(&task)[0].finished_at.is_some());
    });
    each(|w| {
        let (task, _) = w.in_review();
        w.decide(&task, by(DecisionKind::RejectTodo, "ann", "h1"))
            .unwrap();
        let t = w.queue.get(&task).unwrap().unwrap();
        assert!(t.place_in(Phase::Todo));
        assert_eq!((t.attempt, t.unit, t.reported_at), (2, None, None));
        assert_eq!(t.reject_note.as_deref(), Some("do it over"));
        assert!(!t.evidence.returned());
        assert!(w.queue.plan(&task).unwrap().is_some());
        // The next start plans again: the plan it had moves nothing on.
        w.change_at(w.now + 10, |b| {
            b.enter(&task, Phase::Plan, MoveCause::Started, w.now + 10);
        });
        assert_eq!(w.phase(&task), "plan");
    });
}

#[test]
fn the_first_approval_names_the_drafts_to_make_ready_once() {
    each(|w| {
        let (task, monitor) = w.in_review();
        let draft = PrDetails {
            draft: true,
            ..PrDetails::default()
        };
        w.store_read(&monitor, draft, "h1", Ci::Passing);
        w.decide(&task, by(DecisionKind::Approve, "ann", "h1"))
            .unwrap();
        let ready = |all: &[DecidedPr]| all[0].ready.clone();
        assert_eq!(
            ready(&w.decisions(&task)[0].decision.heads),
            Some(Ready::Due)
        );
    });
}

#[test]
fn the_reminder_is_due_once_in_a_stay_and_a_merge_past_the_gate_is_marked_once() {
    each(|w| {
        let (task, monitor) = w.in_review();
        let day = 24 * 3600;
        assert_eq!(w.change_at(w.now + day - 1, |_| ()).1.overdue.len(), 0);
        let due = w.change_at(w.now + day, |_| ()).1.overdue;
        assert_eq!(due, vec![task.clone()]);
        assert_eq!(w.change_at(w.now + day + 9, |_| ()).1.overdue.len(), 0);

        w.read_at(&monitor, "h1", "", PrState::Merged, Ci::Passing);
        assert_eq!(w.phase(&task), "done");
        let t = w.queue.get(&task).unwrap().unwrap();
        assert!(t.merged_without_approval);
        assert_eq!(w.change(|_| ()).1.unapproved.len(), 0);
    });
}
