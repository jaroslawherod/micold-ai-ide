//! A child's state as the coordinator page shows it (#2778 M3, FR-025, FR-026), derived from the
//! unit, its session and the unit's messages; never stored (data-model.md, *Child state*).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::board::Phase;
use super::message::Outcome;
use super::unit::UnitState;

/// The six states of a child (FR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChildState {
    /// Running with nothing for the user.
    Working,
    /// An escalated question is open, or the session waits at a permission prompt.
    WaitingOnUser,
    /// Reported done with a pull request; the unit is not closed yet.
    ReadyForReview,
    /// Closed by the coordinator (or by its removal).
    Done,
    /// The unit failed, or reported a failed outcome.
    Failed,
    /// The unit was stopped.
    Stopped,
}

/// The latest `done` of a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatestDone {
    /// Its outcome.
    pub outcome: Outcome,
    /// Whether it named at least one pull request.
    pub has_pr: bool,
}

/// What [`child_state`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChildFacts {
    /// The unit's stored state.
    pub unit: UnitState,
    /// The session waits at a permission prompt.
    pub permission_prompt: bool,
    /// The unit has an escalated question nobody answered yet.
    pub escalated_question: bool,
    /// The unit's latest `done`, if any.
    pub latest_done: Option<LatestDone>,
    /// The phase of the unit's item on the board (#2814); `None` for a unit without an open item.
    pub phase: Option<Phase>,
}

/// The child state of `facts`: the first rule that matches wins (data-model.md).
pub fn child_state(facts: ChildFacts) -> ChildState {
    let done_outcome = facts.latest_done.map(|d| d.outcome);
    if facts.escalated_question || facts.permission_prompt {
        return ChildState::WaitingOnUser;
    }
    if facts.unit == UnitState::Failed || done_outcome == Some(Outcome::Failed) {
        return ChildState::Failed;
    }
    if facts.unit == UnitState::Stopped {
        return ChildState::Stopped;
    }
    if let (Some(phase), true) = (facts.phase, facts.unit != UnitState::Done) {
        return match phase {
            Phase::ReviewShip => ChildState::ReadyForReview,
            Phase::Todo | Phase::Plan | Phase::Implement | Phase::Ci | Phase::Handoff => {
                ChildState::Working
            }
        };
    }
    if facts.unit != UnitState::Done
        && facts
            .latest_done
            .is_some_and(|d| d.outcome == Outcome::Succeeded && d.has_pr)
    {
        return ChildState::ReadyForReview;
    }
    if facts.unit == UnitState::Done {
        return ChildState::Done;
    }
    ChildState::Working
}

/// The unit state to record when a running unit's session ends (FR-026): none when the unit has
/// already reported done (only `close_unit` or the coordinator's removal moves it on), else
/// `fallback`, the state the session end means by itself.
pub fn on_session_end(unit: UnitState, has_done: bool, fallback: UnitState) -> Option<UnitState> {
    if unit != UnitState::Running || has_done {
        None
    } else {
        Some(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(unit: UnitState) -> ChildFacts {
        ChildFacts {
            unit,
            permission_prompt: false,
            escalated_question: false,
            latest_done: None,
            phase: None,
        }
    }

    fn done(outcome: Outcome, has_pr: bool) -> Option<LatestDone> {
        Some(LatestDone { outcome, has_pr })
    }

    #[test]
    fn an_item_on_the_board_shows_its_phase() {
        use ChildState as C;
        use UnitState as U;
        let in_phase = |phase, facts: ChildFacts| ChildFacts {
            phase: Some(phase),
            ..facts
        };
        let reported = ChildFacts {
            latest_done: done(Outcome::Succeeded, true),
            ..facts(U::Running)
        };
        for phase in [Phase::Plan, Phase::Implement, Phase::Ci] {
            assert_eq!(
                child_state(in_phase(phase, reported)),
                C::Working,
                "{phase:?}"
            );
        }
        let review = in_phase(Phase::ReviewShip, facts(U::Running));
        assert_eq!(child_state(review), C::ReadyForReview);
        // The rules above the phase still win.
        let asks = ChildFacts {
            escalated_question: true,
            ..review
        };
        assert_eq!(child_state(asks), C::WaitingOnUser);
        assert_eq!(
            child_state(in_phase(Phase::ReviewShip, facts(U::Failed))),
            C::Failed
        );
        assert_eq!(
            child_state(in_phase(Phase::ReviewShip, facts(U::Stopped))),
            C::Stopped
        );
        assert_eq!(
            child_state(in_phase(Phase::ReviewShip, facts(U::Done))),
            C::Done
        );
    }

    #[test]
    fn precedence_first_match_wins() {
        use ChildState as C;
        use UnitState as U;
        let cases: Vec<(&str, ChildFacts, C)> = vec![
            ("running", facts(U::Running), C::Working),
            (
                "escalated beats failed",
                ChildFacts {
                    escalated_question: true,
                    ..facts(U::Failed)
                },
                C::WaitingOnUser,
            ),
            (
                "permission prompt",
                ChildFacts {
                    permission_prompt: true,
                    ..facts(U::Running)
                },
                C::WaitingOnUser,
            ),
            ("unit failed", facts(U::Failed), C::Failed),
            (
                "done failed beats stopped",
                ChildFacts {
                    latest_done: done(Outcome::Failed, false),
                    ..facts(U::Stopped)
                },
                C::Failed,
            ),
            ("stopped", facts(U::Stopped), C::Stopped),
            (
                "succeeded with pr",
                ChildFacts {
                    latest_done: done(Outcome::Succeeded, true),
                    ..facts(U::Running)
                },
                C::ReadyForReview,
            ),
            (
                "succeeded without pr keeps working",
                ChildFacts {
                    latest_done: done(Outcome::Succeeded, false),
                    ..facts(U::Running)
                },
                C::Working,
            ),
            (
                "closed with pr is done",
                ChildFacts {
                    latest_done: done(Outcome::Succeeded, true),
                    ..facts(U::Done)
                },
                C::Done,
            ),
            ("done", facts(U::Done), C::Done),
        ];
        for (name, input, want) in cases {
            assert_eq!(child_state(input), want, "{name}");
        }
    }

    #[test]
    fn a_session_end_after_done_leaves_the_unit_running() {
        use UnitState as U;
        assert_eq!(on_session_end(U::Running, true, U::Stopped), None);
        assert_eq!(
            on_session_end(U::Running, false, U::Failed),
            Some(U::Failed)
        );
        assert_eq!(on_session_end(U::Done, false, U::Stopped), None);
    }

    #[test]
    fn the_wire_names_are_snake_case() {
        let text = serde_json::to_string(&ChildState::ReadyForReview).unwrap();
        assert_eq!(text, "\"ready_for_review\"");
    }
}
