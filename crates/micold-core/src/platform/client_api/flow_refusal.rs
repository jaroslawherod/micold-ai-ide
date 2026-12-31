//! Why the flow of a project kept a task from starting (#3060, FR-013, FR-020, FR-023): what the card
//! shows and, as text, what the coordinator reads.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The last start of a task was refused for its project's flow, or its worker gave it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FlowRefusal {
    /// The project's files have mistakes.
    Mistakes {
        /// The commit of the default branch they were read from.
        commit: String,
        /// They, never empty: all of them, or as many as [`FlowRefusal::of_mistakes`] keeps.
        mistakes: Vec<FlowMistake>,
        /// How many there are beside them.
        #[serde(default, skip_serializing_if = "none")]
        more: u32,
    },
    /// What a start needs could not be read or checked: no mistake of the project's is known.
    Unreadable {
        /// What stood in the way.
        reason: FlowUnread,
        /// What could not be read, and the answer to it.
        detail: String,
    },
    /// The worker found that the issue says too little to begin.
    NotReady {
        /// What is missing.
        missing: Vec<String>,
    },
}

/// The most mistakes that a refusal keeps, and the most bytes of their texts. A file of a few kilobytes
/// has room for thousands, which nobody reads and each look at the board would carry.
const MOST_MISTAKES: usize = 100;
const MOST_TEXT: usize = 32 * 1024;
/// The most bytes of one text of a mistake, which may quote a file.
const MOST_OF_ONE: usize = 1024;

#[allow(clippy::trivially_copy_pass_by_ref)] // What serde calls.
fn none(more: &u32) -> bool {
    *more == 0
}

/// One mistake in a project's flow files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FlowMistake {
    /// The file, from the root of the harness repository.
    pub file: String,
    /// The line, when the mistake is in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// The action or the step it belongs to.
    #[serde(default, rename = "where", skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// What is wrong, in the words of `micold-flow check`.
    pub reason: String,
}

/// Why a project's flow could not be read or checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FlowUnread {
    /// The harness repository, or one whose default branch is needed, is not on GitHub.
    NotOnGithub,
    /// GitHub gave no answer in time, or one that is none.
    NoAnswer,
    /// GitHub refused to answer: the token, or too many requests.
    Refused,
    /// The repository or its default branch is not there, or the token does not see it.
    NotFound,
    /// The labels of the task's issue.
    LabelsUnread,
    /// The files were read, and the check of them did not come to an answer.
    CheckFailed,
    /// The flows of other projects were still being read, and no time was left for this one.
    StillBeingRead,
}

impl FlowMistake {
    /// `file:line: reason`, as `micold-flow check` prints it.
    #[must_use]
    pub fn text(&self) -> String {
        let line = self.line.map(|line| format!(":{line}")).unwrap_or_default();
        format!("{}{line}: {}", self.file, self.reason)
    }
}

fn shortened(mut text: String) -> String {
    if text.len() > MOST_OF_ONE {
        let end = (0..=MOST_OF_ONE)
            .rev()
            .find(|&at| text.is_char_boundary(at));
        text.truncate(end.unwrap_or_default());
        text.push('\u{2026}');
    }
    text
}

impl FlowRefusal {
    /// The refusal for `all` the mistakes in the files of `commit`: the first of them, up to 100 and
    /// 32 KiB, and how many more there are.
    #[must_use]
    pub fn of_mistakes(commit: String, all: Vec<FlowMistake>) -> Self {
        let (found, mut left) = (all.len(), MOST_TEXT);
        let short = all.into_iter().map(|one| FlowMistake {
            file: shortened(one.file),
            place: one.place.map(shortened),
            reason: shortened(one.reason),
            ..one
        });
        let room = |one: &FlowMistake| {
            let size = one.text().len() + one.place.as_ref().map_or(0, String::len);
            let fits = size <= left;
            left = left.saturating_sub(size);
            fits
        };
        let mistakes: Vec<FlowMistake> = short.take(MOST_MISTAKES).take_while(room).collect();
        Self::Mistakes {
            commit,
            more: u32::try_from(found - mistakes.len()).unwrap_or(u32::MAX),
            mistakes,
        }
    }

    /// Whether the check itself did not finish: it says nothing about the project, and a later start
    /// may end it, so the task is not set aside (#3284).
    #[must_use]
    pub fn unfinished_check(&self) -> bool {
        matches!(
            self,
            Self::Unreadable {
                reason: FlowUnread::CheckFailed,
                ..
            }
        )
    }

    /// The code of this refusal in [`crate::platform::mcp::errors::REFUSALS`].
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Mistakes { .. } => "flow_mistakes",
            Self::Unreadable { .. } => "flow_unreadable",
            Self::NotReady { .. } => "not_ready",
        }
    }

    /// What the coordinator reads: each mistake on a line of its own and how many more there are, or what
    /// could not be read.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Mistakes {
                commit,
                mistakes,
                more,
            } => {
                let mut lines: Vec<String> = mistakes.iter().map(FlowMistake::text).collect();
                if *more > 0 {
                    lines.push(format!("and {more} more: `micold-flow check` prints all of them"));
                }
                format!(
                    "the project's flow files have mistakes, so the task stays in TODO. Correct them \
                     on the default branch of its harness repository (read at commit {commit}), or set \
                     what the project's workers lack, and start the task again:\n{}",
                    lines.join("\n")
                )
            }
            Self::Unreadable { detail, .. } => format!(
                "the project's flow could not be read, so the task stays in TODO: {detail}. A later \
                 start tries again"
            ),
            Self::NotReady { missing } => {
                format!("the issue is not ready: {}", missing.join("; "))
            }
        }
    }
}
