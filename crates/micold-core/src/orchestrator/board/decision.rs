//! The approval gate as pure rules (#2814 M3): what a user decided about an item in REVIEW/SHIP,
//! what its merge still waits for (FR-043, FR-044, the table of FR-049), and how long it waits.

use super::{
    checks, latest, Board, Checks, CiReason, Ending, Facts, Item, ItemState, Limits, Phase,
    PrFacts, PrState,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What was decided about an item in REVIEW/SHIP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    /// The owner approved it.
    Approve,
    /// The runtime's own, in a project that requires no approval (FR-049).
    Auto,
    /// A user asked for changes.
    Changes,
    /// Rejected, and over.
    RejectClose,
    /// Rejected, and back to TODO.
    RejectTodo,
}

impl DecisionKind {
    /// Every kind.
    pub const ALL: [Self; 5] = [
        Self::Approve,
        Self::Auto,
        Self::Changes,
        Self::RejectClose,
        Self::RejectTodo,
    ];

    /// Whether it lets the runtime merge.
    pub fn merges(self) -> bool {
        matches!(self, Self::Approve | Self::Auto)
    }

    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Auto => "auto",
            Self::Changes => "changes",
            Self::RejectClose => "reject_close",
            Self::RejectTodo => "reject_todo",
        }
    }

    /// The kind `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == text)
    }
}

/// What became of one pull request under a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrResult {
    /// The runtime merged it.
    Merged,
    /// GitHub refused the merge.
    Refused,
    /// The runtime closed it unmerged.
    Closed,
}

/// Whether a draft was made ready for review (FR-056).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ready {
    /// To be done.
    Due,
    /// The runtime did it.
    Done,
    /// It was ready.
    Already,
    /// GitHub refused or was not reached, with its reason; tried again.
    Failed(String),
}

/// One pull request of a decision: the entry of `task_decisions.heads`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecidedPr {
    /// Its repository's label.
    pub repository: String,
    /// Its number.
    pub number: u64,
    /// The head commit the user saw.
    pub head: String,
    /// What became of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<PrResult>,
    /// When, Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_at: Option<i64>,
    /// Why it was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// [`PrFacts::fingerprint`] at the refusal: the request goes out again only for others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused_facts: Option<String>,
    /// Whether it was made ready for review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<Ready>,
}

/// A decision about an item, as the rules read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// Its id.
    pub id: String,
    /// What was decided.
    pub kind: DecisionKind,
    /// Neither void nor finished.
    pub open: bool,
    /// A merge request of it is under way: nothing moves, ends or voids the item (FR-042).
    pub merging: bool,
    /// The pull requests it covers.
    pub heads: Vec<DecidedPr>,
}

impl Decision {
    /// Its entry for `pr`.
    pub fn entry(&self, pr: &PrFacts) -> Option<&DecidedPr> {
        self.heads
            .iter()
            .find(|h| h.repository == pr.repository && h.number == pr.number)
    }
}

/// What an item in REVIEW/SHIP waits for before the runtime merges it, the first that holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// It is not in REVIEW/SHIP, or it leaves it.
    Closed,
    /// A merge request is under way.
    Merging,
    /// The owner's approval.
    Decision,
    /// It is BLOCKED.
    Blocked,
    /// The item it comes after is not DONE, or it gave up its slot for it.
    Dependency,
    /// Its checks are not green.
    Checks,
    /// A pull request has no check, and the project does not count that as green.
    NoChecks,
    /// GitHub cannot be read.
    Unreadable(CiReason),
    /// A review that GitHub requires.
    GithubReview,
    /// Another rule of GitHub.
    GithubRule,
    /// GitHub refused the merge, and nothing changed since.
    Refused(String),
    /// A draft has to be made ready for review first.
    Draft {
        /// The pull request, as [`PrFacts::key`].
        pr: String,
    },
    /// Nothing: this pull request is merged next, at this head.
    Merge {
        /// Its repository's label.
        repository: String,
        /// Its number.
        number: u64,
        /// The commit.
        head: String,
    },
}

/// What the merge of `item` waits for.
pub fn gate(_board: &Board, _item: &Item, _facts: &Facts) -> Gate {
    Gate::Closed
}

/// Whether a pull request of the item was merged by anything but the runtime in a project that
/// requires an approval (FR-047).
pub fn merged_without_approval(_facts: &Facts) -> bool {
    false
}

/// How long an item was in REVIEW/SHIP with a slot in this stay (FR-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReviewClock {
    /// Seconds of the finished parts of the stay.
    pub waited: i64,
    /// Since when the running part runs, Unix seconds.
    pub since: Option<i64>,
}

impl ReviewClock {
    /// The clock of `item` at `now`: it runs in REVIEW/SHIP with a slot, stands while the item is
    /// paused for its dependency, and is cleared elsewhere.
    pub fn tick(self, _item: &Item, _now: i64) -> Self {
        self
    }

    /// The seconds at `now`.
    pub fn seconds(self, now: i64) -> i64 {
        self.waited + self.since.map_or(0, |since| (now - since).max(0))
    }

    /// Whether the user is reminded now: once per stay, `reminded` says it was.
    pub fn is_due(self, _reminded: bool, _limits: &Limits, _now: i64) -> bool {
        false
    }
}
