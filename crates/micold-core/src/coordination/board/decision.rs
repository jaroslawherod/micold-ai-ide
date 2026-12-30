//! The approval gate as pure rules (#2814 M3): what a user decided about an item in REVIEW/SHIP,
//! what its merge still waits for (FR-043, FR-044, the table of FR-049), and how long it waits.

use super::{
    latest, observe, BlockCause, Board, Checks, CiReason, Ending, Facts, Item, ItemState, Limits,
    Phase, PrFacts, PrState, Slot,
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

/// Requests about a pull request that failed in a row, each sent again after a longer wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tries {
    /// How many failed.
    pub count: u32,
    /// When the last one did, Unix seconds.
    pub at: i64,
}

impl Tries {
    /// The longest wait, in seconds.
    const MAX_WAIT: i64 = 3600;

    /// One more after `before` failed at `now`.
    pub fn failed(before: Option<Self>, now: i64) -> Self {
        Self {
            count: before.map_or(0, |t| t.count).saturating_add(1),
            at: now,
        }
    }

    /// Whether the next request may go out: 10 s after the first failure, then twice as long
    /// after each, up to an hour. A failure in the future says that the clock went back since.
    pub fn is_due(self, now: i64) -> bool {
        let doubled = self.count.saturating_sub(1).min(16);
        self.at > now || now - self.at >= (10_i64 << doubled).min(Self::MAX_WAIT)
    }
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
    /// The failed requests since the last one that GitHub answered with a yes or a no.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tries: Option<Tries>,
}

impl DecidedPr {
    /// How it is named, as [`PrFacts::key`].
    pub fn key(&self) -> String {
        format!("{}#{}", self.repository, self.number)
    }

    /// Whether a request about it may go out at `now`.
    pub fn is_due(&self, now: i64) -> bool {
        self.tries.is_none_or(|t| t.is_due(now))
    }

    /// Notes at `now` that a request about it failed.
    pub fn failed(&mut self, now: i64) {
        self.tries = Some(Tries::failed(self.tries, now));
    }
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
    /// It is on hold: only a rejection is taken (#2956 FR-010).
    OnHold,
    /// It was resumed and waits for a slot in REVIEW/SHIP.
    NoSlot,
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
    /// Another rule of GitHub, or GitHub has not said yet whether one holds.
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

/// What the merge of `item` waits for. Every pull request has to be ready before the first one is
/// merged; they go in the order of their repositories' labels.
pub fn gate(board: &Board, item: &Item, facts: &Facts) -> Gate {
    let Some(open) = item.open().filter(|o| o.phase == Phase::ReviewShip) else {
        return Gate::Closed;
    };
    if facts.decision().is_some_and(|d| d.merging) {
        return Gate::Merging;
    }
    if open.on_hold() {
        return Gate::OnHold;
    }
    let Some(seen) = observe(board, item, facts) else {
        return Gate::Closed;
    };
    if seen.ending.is_some() || seen.want.is_some() {
        return Gate::Closed;
    }
    if !seen.blocks.is_empty() {
        return Gate::Blocked;
    }
    if matches!(open.slot, Slot::AfterHold { .. } | Slot::Released) {
        return Gate::NoSlot;
    }
    if facts.approval().is_none() && !facts.approval_off {
        return Gate::Decision;
    }
    let done = |after: &String| {
        board
            .item(after)
            .is_some_and(|dep| dep.state == ItemState::Ended(Ending::Done))
    };
    if !open.holds_slot() || !item.after.as_ref().is_none_or(done) {
        return Gate::Dependency;
    }
    match seen.checks {
        Checks::Green => {}
        Checks::NoChecks => return Gate::NoChecks,
        Checks::Unreadable(reason) => return Gate::Unreadable(reason),
        Checks::NotReported | Checks::Pending | Checks::Failed => return Gate::Checks,
    }
    let mut prs = latest(&facts.prs);
    prs.retain(|pr| pr.state != PrState::Merged);
    let waits = prs.iter().find_map(|pr| rule(facts, pr));
    let next = || {
        prs.first().map(|pr| Gate::Merge {
            repository: pr.repository.clone(),
            number: pr.number,
            head: pr.head.clone(),
        })
    };
    waits.or_else(next).unwrap_or(Gate::Closed)
}

/// What GitHub or its last answer holds the merge of `pr` with.
fn rule(facts: &Facts, pr: &PrFacts) -> Option<Gate> {
    if pr.review_required {
        return Some(Gate::GithubReview);
    }
    let refused = facts
        .approval()
        .and_then(|d| d.entry(pr))
        .filter(|e| e.result == Some(PrResult::Refused))
        .filter(|e| e.refused_facts.as_deref() == Some(pr.fingerprint().as_str()));
    if let Some(entry) = refused {
        return Some(Gate::Refused(entry.reason.clone().unwrap_or_default()));
    }
    if pr.conflict || pr.behind || pr.rules_unknown {
        return Some(Gate::GithubRule);
    }
    // GitHub calls a draft blocked for being one: what else blocks it shows once it is ready.
    if pr.draft {
        return Some(Gate::Draft { pr: pr.key() });
    }
    pr.rule_blocks.then_some(Gate::GithubRule)
}

/// Whether a pull request of the item was merged by anything but the runtime in a project that
/// requires an approval (FR-047).
pub fn merged_without_approval(facts: &Facts) -> bool {
    !facts.approval_off
        && !facts.decision().is_some_and(|d| d.merging)
        && latest(&facts.prs)
            .into_iter()
            .any(|pr| pr.state == PrState::Merged && !facts.merged_by_runtime(pr))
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
    /// paused for its dependency or held for the user's go-ahead (#3072), and is cleared elsewhere.
    pub fn tick(self, item: &Item, now: i64) -> Self {
        let Some(open) = item.open().filter(|o| o.phase == Phase::ReviewShip) else {
            return Self::default();
        };
        let runs = open.holds_slot() && !open.blocks.contains(&BlockCause::GoAhead);
        match (runs, self.since) {
            (true, None) => Self {
                since: Some(now),
                ..self
            },
            (false, Some(_)) => Self {
                waited: self.seconds(now),
                since: None,
            },
            _ => self,
        }
    }

    /// The seconds at `now`.
    pub fn seconds(self, now: i64) -> i64 {
        self.waited + self.since.map_or(0, |since| (now - since).max(0))
    }

    /// Whether the user is reminded now: once per stay, `reminded` says it was.
    pub fn is_due(self, reminded: bool, limits: &Limits, now: i64) -> bool {
        !reminded
            && self.since.is_some()
            && self.seconds(now) >= i64::from(limits.review_reminder_hours) * 3600
    }
}
