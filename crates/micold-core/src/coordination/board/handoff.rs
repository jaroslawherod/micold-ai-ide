//! HANDOFF (#3159, `specs/3159-handoff-phase/`): after the merge the worker says whether the task
//! is complete. Its answers, when a report contradicts what is known, and what a report says about
//! the next step.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{latest, Evidence, Facts, PrEvidence, PrState};

/// The most entries of one list of a report.
const MAX_ENTRIES: usize = 50;

/// What the worker says of the task's issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IssueAnswer {
    /// The worker closed it: the task is complete.
    Closed,
    /// It stays open, or closing it is only recommended: `remaining` says why.
    Open,
    /// The task has no issue.
    None,
}

impl IssueAnswer {
    /// The text of the tool's argument.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Open => "open",
            Self::None => "none",
        }
    }
}

/// The three answers of a handoff report, with what is left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Handoff {
    /// Whether all of its pull requests are merged.
    pub prs_merged: bool,
    /// Changes of the task's own scope that are still needed; they send it back to IMPLEMENT.
    #[serde(default)]
    pub changes_needed: Vec<String>,
    /// The issue: closed, open or none.
    pub issue: IssueAnswer,
    /// What else is left: follow-up issues, why the issue stays open.
    #[serde(default)]
    pub remaining: Vec<String>,
}

impl Handoff {
    /// Why the report cannot stand, given whether a pull request of the task is not merged.
    pub fn contradiction(&self, unmerged: bool) -> Option<&'static str> {
        let lists = || self.changes_needed.iter().chain(&self.remaining);
        if self.changes_needed.len() > MAX_ENTRIES || self.remaining.len() > MAX_ENTRIES {
            return Some("a list of the report has at most 50 entries");
        }
        if lists().any(|entry| entry.trim().is_empty()) {
            return Some("an entry of changes_needed and of remaining must not be blank");
        }
        let nothing_left = self.changes_needed.is_empty() && self.remaining.is_empty();
        if self.prs_merged && unmerged {
            return Some("prs_merged is true, but a pull request of the task is not merged");
        }
        if !self.prs_merged && nothing_left {
            return Some("prs_merged is false: say in changes_needed or remaining what is left");
        }
        if self.issue == IssueAnswer::Open && nothing_left {
            return Some("issue is open: say in changes_needed or remaining what is left");
        }
        None
    }

    /// The report as people and the coordinator read it.
    pub fn text(&self) -> String {
        let mut text = format!(
            "Handoff: pull requests merged: {}; issue: {}.",
            if self.prs_merged { "yes" } else { "no" },
            self.issue.as_str()
        );
        for (title, entries) in [
            ("Changes needed", &self.changes_needed),
            ("Remaining", &self.remaining),
        ] {
            if !entries.is_empty() {
                text.push_str(&format!("\n{title}:"));
                for entry in entries {
                    text.push_str(&format!("\n- {entry}"));
                }
            }
        }
        text
    }
}

/// Whether every repository's latest pull request of `facts` is merged, and no older one is open
/// that the runtime would still merge. False without a pull request.
pub(super) fn all_merged(facts: &Facts) -> bool {
    let latest = latest(&facts.prs);
    !latest.is_empty()
        && latest.iter().all(|pr| pr.state == PrState::Merged)
        && (facts.prs.iter().all(|pr| pr.state != PrState::Open)
            || latest.iter().all(|pr| facts.merged_by_runtime(pr)))
}

/// Whether a pull request of `facts` was merged that no HANDOFF was entered for yet.
pub(super) fn merged_anew(facts: &Facts) -> bool {
    latest(&facts.prs)
        .into_iter()
        .any(|pr| !facts.evidence.has_handed(pr))
}

/// What an item enters HANDOFF with: its merged pull requests.
pub(super) fn handed(facts: &Facts) -> Evidence {
    let prs = latest(&facts.prs).into_iter();
    let entry = || PrEvidence {
        handed: true,
        ..PrEvidence::default()
    };
    Evidence(prs.map(|pr| (pr.key(), entry())).collect())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{item, pr, reported, tight};
    use super::super::*;
    use super::*;

    fn merged_pr(number: u64) -> PrFacts {
        pr("web", number, PrState::Merged, Ci::None)
    }

    fn answers(changes: &[&str]) -> Handoff {
        Handoff {
            prs_merged: true,
            changes_needed: changes.iter().map(|c| (*c).to_owned()).collect(),
            issue: IssueAnswer::Closed,
            remaining: Vec::new(),
        }
    }

    /// Puts `facts` into a board of one item in `phase` and applies what they mean.
    fn run(board: &mut Board, facts: &Facts) -> Option<Change> {
        let seen = observe(board, &board.items[0], facts).unwrap();
        absorb(board, "t", &seen, 100)
    }

    fn board(phase: Phase) -> Board {
        tight(vec![item("t", phase)], 8)
    }

    fn moved(change: Option<Change>) -> Option<(Phase, MoveCause)> {
        match change? {
            Change::Moved { to, cause, .. } => Some((to, cause)),
            _ => None,
        }
    }

    #[test]
    fn a_merge_moves_a_started_item_to_handoff_at_once() {
        for phase in [Phase::Plan, Phase::Implement, Phase::Ci, Phase::ReviewShip] {
            let mut board = board(phase);
            let change = run(&mut board, &reported(vec![merged_pr(1)]));
            assert_eq!(
                moved(change),
                Some((Phase::Handoff, MoveCause::Merged)),
                "{phase:?}"
            );
            assert_eq!(board.items[0].phase(), Some(Phase::Handoff));
        }
    }

    #[test]
    fn a_blocked_or_waiting_item_is_moved_too() {
        let mut board = board(Phase::ReviewShip);
        let open = board.items[0].open_mut().unwrap();
        open.blocks.insert(BlockCause::GoAhead);
        open.slot = Slot::Paused;
        run(&mut board, &reported(vec![merged_pr(1)]));
        let open = board.items[0].open().unwrap();
        assert_eq!((open.phase, open.holds_slot()), (Phase::Handoff, true));
    }

    #[test]
    fn a_merged_item_with_nobody_to_ask_is_done() {
        for facts in [
            Facts {
                worker: Worker::Closed,
                ..reported(vec![merged_pr(1)])
            },
            Facts {
                coordinator_removed: true,
                ..reported(vec![merged_pr(1)])
            },
            Facts {
                no_unit: true,
                ..reported(vec![merged_pr(1)])
            },
        ] {
            for phase in [Phase::Ci, Phase::Handoff] {
                let mut board = board(phase);
                run(&mut board, &facts);
                assert_eq!(
                    board.items[0].state,
                    ItemState::Ended(Ending::Done),
                    "{phase:?}"
                );
            }
        }
    }

    #[test]
    fn handoff_ends_with_the_report_and_not_before() {
        let mut board = board(Phase::Handoff);
        let mut facts = Facts {
            done: Some(Outcome::Succeeded),
            evidence: handed(&reported(vec![merged_pr(1)])),
            ..reported(vec![merged_pr(1)])
        };
        assert_eq!(run(&mut board, &facts), None);
        assert_eq!(board.items[0].phase(), Some(Phase::Handoff));

        facts.handoff = Some(answers(&[]));
        let seen = observe(&board, &board.items[0], &facts).unwrap();
        assert_eq!(seen.ending, Some((Ending::Done, MoveCause::HandedOff)));
    }

    #[test]
    fn work_left_returns_it_to_implement_and_the_old_merge_keeps_it_there() {
        let mut board = board(Phase::Handoff);
        let mut facts = Facts {
            handoff: Some(answers(&["the docs"])),
            evidence: handed(&reported(vec![merged_pr(1)])),
            reported_at: Some(10),
            prs: vec![merged_pr(1)],
            ..Facts::default()
        };
        let seen = observe(&board, &board.items[0], &facts).unwrap();
        assert_eq!(seen.want, Some((Phase::Implement, MoveCause::WorkLeft)));

        board.items[0].enter(Phase::Implement, 100);
        facts.handoff = None;
        facts.reported_at = None;
        assert_eq!(run(&mut board, &facts), None);
        assert_eq!(board.items[0].phase(), Some(Phase::Implement));

        // A new pull request that merges is handed off again.
        facts.prs.push(merged_pr(2));
        assert_eq!(
            moved(run(&mut board, &facts)),
            Some((Phase::Handoff, MoveCause::Merged))
        );
    }

    #[test]
    fn a_returned_item_with_nothing_left_ends_with_its_report() {
        let mut board = board(Phase::Implement);
        let facts = Facts {
            handoff: Some(answers(&[])),
            evidence: handed(&reported(vec![merged_pr(1)])),
            ..reported(vec![merged_pr(1)])
        };
        run(&mut board, &facts);
        assert_eq!(board.items[0].state, ItemState::Ended(Ending::Done));
    }

    #[test]
    fn a_failed_worker_marks_the_item_and_does_not_end_it() {
        let mut board = board(Phase::Handoff);
        let facts = Facts {
            worker: Worker::Failed,
            ..reported(vec![merged_pr(1)])
        };
        run(&mut board, &facts);
        let open = board.items[0].open().unwrap();
        assert!(open.blocks.contains(&BlockCause::WorkerFailed));
    }

    #[test]
    fn handoff_has_no_limit_and_its_worker_is_wanted() {
        assert_eq!(Limits::default().of(Phase::Handoff), None);
        let it = item("t", Phase::Handoff);
        assert!(wants_session(&it, Judged::Accepted));
    }

    #[test]
    fn a_report_that_contradicts_itself_or_the_reads_is_refused() {
        let ok = answers(&[]);
        assert_eq!(ok.contradiction(false), None);
        assert!(ok.contradiction(true).is_some());
        let unmerged = Handoff {
            prs_merged: false,
            ..answers(&[])
        };
        assert!(unmerged.contradiction(false).is_some());
        let open = Handoff {
            issue: IssueAnswer::Open,
            ..answers(&[])
        };
        assert!(open.contradiction(false).is_some());
        assert!(answers(&["  "]).contradiction(false).is_some());
    }

    #[test]
    fn the_report_reads_as_text() {
        let report = Handoff {
            remaining: vec!["#9 follow-up".into()],
            ..answers(&["the docs"])
        };
        assert_eq!(
            report.text(),
            "Handoff: pull requests merged: yes; issue: closed.\nChanges needed:\n- the docs\n\
             Remaining:\n- #9 follow-up"
        );
    }
}
