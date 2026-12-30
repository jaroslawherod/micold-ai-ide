//! What a refused report of a pull request says (#3061 FR-006, FR-009, contracts/tools-and-client.md).

use super::{MissingStep, StepKnown, StepOutcome};

/// How much of a commit is shown.
const SHOWN: usize = 12;

/// Who reads the refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    /// The worker that reported.
    Worker,
    /// The coordinator that has the pull request watched for the task.
    Coordinator,
}

/// Why a refused report holds up nothing (FR-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoldsNothing {
    /// It is not of a branch of the task, and was never accepted for it.
    OtherBranch {
        /// The branches of the task.
        branches: Vec<String>,
    },
    /// It is merged.
    Merged,
    /// It is closed.
    Closed,
    /// A newer one of its repository is accepted.
    Older {
        /// That one, as `shop#9`.
        newer: String,
    },
}

/// A report that is refused.
#[derive(Debug, Clone)]
pub struct RefusedReport<'a> {
    /// The pull request, as `shop#5`.
    pub pr: &'a str,
    /// Its commit.
    pub commit: &'a str,
    /// The steps that did not pass for it.
    pub missing: &'a [MissingStep],
    /// Where the task is, as `IMPLEMENT`, and whether that is past IMPLEMENT.
    pub place: (&'a str, bool),
    /// Why it holds up nothing; none for one that stands.
    pub holds_nothing: Option<&'a HoldsNothing>,
}

impl RefusedReport<'_> {
    /// The refusal for `reader`: the steps, where the task is, and what can be done.
    pub fn text(&self, reader: Reader) -> String {
        let (place, past) = self.place;
        let mut third = match self.holds_nothing {
            Some(why) => why.text(self.pr),
            None if past => format!("The task stays where it is, in {place}."),
            None => format!("The task stays in {place}."),
        };
        let ways = match reader {
            Reader::Worker => {
                third.push_str(
                    " Run them with the flow program (`next`), push the commit they passed for, and \
                     report again.",
                );
                "A step that cannot pass: ask your coordinator with ask_coordinator, then try it again. When \
                 the step itself is wrong, it is corrected in the project's flow files, or its action is \
                 skipped there with a reason; this task keeps the flow it started with, so its unit is closed \
                 and the work is queued again. Nobody can waive a step."
            }
            Reader::Coordinator => {
                third.push_str(
                    " Its worker runs them with the flow program (`next`), pushes the commit they passed for, \
                     and reports again.",
                );
                "A step that cannot pass: the worker asks you, and tries it again after your answer \
                 (answer_question). When the step itself is wrong, have it corrected in the project's flow \
                 files, or its action skipped there with a reason; this task keeps the flow it started with, \
                 so call close_unit and queue the work again. Nobody can waive a step."
            }
        };
        format!(
            "pull request {} was not accepted: steps of the task's flow have not passed for its commit {}.\n\
             {}\n{third}\n{ways}",
            self.pr,
            short(self.commit),
            lines(self.missing).join("\n"),
        )
    }
}

impl HoldsNothing {
    /// Why the pull request `pr` holds up nothing, as a sentence.
    pub fn text(&self, pr: &str) -> String {
        match self {
            Self::OtherBranch { branches } => {
                let of = match branches.as_slice() {
                    [] => "of no branch of this task".to_owned(),
                    [one] => format!("not of this task's branch `{one}`"),
                    more => format!("of none of this task's branches `{}`", more.join("`, `")),
                };
                format!(
                    "{pr} is {of}, so it holds up nothing. If the number is wrong, report the right one."
                )
            }
            Self::Merged => format!("{pr} is merged, so it holds up nothing."),
            Self::Closed => format!("{pr} is closed, so it holds up nothing."),
            Self::Older { newer } => {
                format!("{pr} is older than {newer}, which is accepted, so it holds up nothing.")
            }
        }
    }
}

/// One line for each of `missing`: its action, the step and what is known of it.
pub fn lines(missing: &[MissingStep]) -> Vec<String> {
    let line = |step: &MissingStep| {
        let known = step.known.text();
        format!(
            "- {}, step {} ({}): {known}",
            step.action, step.id, step.name
        )
    };
    missing.iter().map(line).collect()
}

impl StepKnown {
    /// What is known, in words.
    pub fn text(&self) -> String {
        let of = |word: &str, reason: &Option<String>, cut: bool| match reason {
            Some(reason) => format!("{word}: {reason}{}", if cut { " (cut)" } else { "" }),
            None => word.to_owned(),
        };
        match self {
            Self::NeverRan => "never ran".to_owned(),
            Self::UnderWay => "is under way".to_owned(),
            Self::Failed { reason, cut, .. } => of("failed", reason, *cut),
            Self::Stopped { reason, cut, .. } => of("stopped", reason, *cut),
            Self::OtherCommit { result, commit } => {
                let which = commit.as_deref().map(|c| format!(", {}", short(c)));
                let which = which.unwrap_or_default();
                format!("{} for another commit{which}", did(*result))
            }
            Self::Uncommitted { result } => format!("{} with uncommitted files", did(*result)),
        }
    }
}

fn did(result: StepOutcome) -> &'static str {
    match result {
        StepOutcome::DidNotApply => "did not apply",
        _ => "passed",
    }
}

fn short(commit: &str) -> &str {
    commit.get(..SHOWN).unwrap_or(commit)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "1a2b3c4d5e6f7a8b";

    fn step(action: &str, name: &str, known: StepKnown) -> MissingStep {
        MissingStep {
            action: action.to_owned(),
            id: format!("{action}/1"),
            name: name.to_owned(),
            known,
        }
    }

    fn two() -> Vec<MissingStep> {
        let known = StepKnown::OtherCommit {
            result: StepOutcome::Passed,
            commit: Some("9f8e7d6c5b4a3".to_owned()),
        };
        vec![
            step("check", "test", known),
            step("review", "review", StepKnown::NeverRan),
        ]
    }

    fn refused<'a>(missing: &'a [MissingStep], why: Option<&'a HoldsNothing>) -> RefusedReport<'a> {
        RefusedReport {
            pr: "shop#5",
            commit: COMMIT,
            missing,
            place: ("IMPLEMENT", false),
            holds_nothing: why,
        }
    }

    #[test]
    fn a_worker_reads_each_step_and_both_ways_on() {
        let missing = two();
        let text = refused(&missing, None).text(Reader::Worker);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[..3],
            [
                "pull request shop#5 was not accepted: steps of the task's flow have not passed for its \
                 commit 1a2b3c4d5e6f.",
                "- check, step check/1 (test): passed for another commit, 9f8e7d6c5b4a",
                "- review, step review/1 (review): never ran",
            ]
        );
        assert!(lines[3].starts_with("The task stays in IMPLEMENT. Run them with the flow program"));
        for way in [
            "ask_coordinator",
            "flow files",
            "queued again",
            "Nobody can waive",
        ] {
            assert!(lines[4].contains(way), "{way}: {text}");
        }
        assert_eq!(lines.len(), 5);
    }

    #[test]
    fn a_coordinator_reads_the_same_steps_and_its_own_part() {
        let missing = two();
        let text = refused(&missing, None).text(Reader::Coordinator);
        for part in [
            "check/1",
            "review/1",
            "answer_question",
            "close_unit",
            "Nobody can waive",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("ask_coordinator"), "{text}");
    }

    #[test]
    fn the_third_line_says_where_the_task_is_or_why_nothing_is_held() {
        let missing = two();
        let past = RefusedReport {
            place: ("CI", true),
            ..refused(&missing, None)
        };
        assert!(past
            .text(Reader::Worker)
            .contains("\nThe task stays where it is, in CI."));
        let one = |branches: &[&str]| HoldsNothing::OtherBranch {
            branches: branches.iter().map(|&b| b.to_owned()).collect(),
        };
        let newer = HoldsNothing::Older {
            newer: "shop#9".to_owned(),
        };
        for (why, says) in [
            (one(&["one"]), "is not of this task's branch `one`"),
            (
                one(&["one", "two"]),
                "is of none of this task's branches `one`, `two`",
            ),
            (one(&[]), "is of no branch of this task"),
            (HoldsNothing::Merged, "is merged"),
            (HoldsNothing::Closed, "is closed"),
            (newer, "is older than shop#9, which is accepted"),
        ] {
            let text = refused(&missing, Some(&why)).text(Reader::Worker);
            let line = text.lines().nth(3).unwrap();
            let says = format!("shop#5 {says}, so it holds up nothing.");
            assert!(line.starts_with(&says), "{line}");
            assert!(!text.contains("The task stays"), "{text}");
        }
    }

    #[test]
    fn each_kind_of_what_is_known_has_its_words() {
        let reason = Some("it ended with 1".to_owned());
        let other = |result, commit: Option<&str>| StepKnown::OtherCommit {
            result,
            commit: commit.map(str::to_owned),
        };
        for (known, words) in [
            (StepKnown::UnderWay, "is under way"),
            (
                StepKnown::Failed {
                    code: None,
                    value: None,
                    reason: reason.clone(),
                    cut: false,
                    commit: None,
                },
                "failed: it ended with 1",
            ),
            (
                StepKnown::Stopped {
                    code: None,
                    value: None,
                    reason,
                    cut: true,
                    commit: None,
                },
                "stopped: it ended with 1 (cut)",
            ),
            (
                StepKnown::Stopped {
                    code: None,
                    value: None,
                    reason: None,
                    cut: false,
                    commit: None,
                },
                "stopped",
            ),
            (
                other(StepOutcome::DidNotApply, Some("abc")),
                "did not apply for another commit, abc",
            ),
            (
                other(StepOutcome::Passed, None),
                "passed for another commit",
            ),
            (
                StepKnown::Uncommitted {
                    result: StepOutcome::Passed,
                },
                "passed with uncommitted files",
            ),
            (
                StepKnown::Uncommitted {
                    result: StepOutcome::DidNotApply,
                },
                "did not apply with uncommitted files",
            ),
        ] {
            assert_eq!(known.text(), words);
        }
    }
}
