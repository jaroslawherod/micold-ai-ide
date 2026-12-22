//! The board (#2814): every task of a coordinator's queue is an item in one phase of its project,
//! each phase has a limit, and these pure rules decide every move (research R1). The board service
//! of the orchestrator reads the facts, calls [`observe`] and [`settle`] in one transaction and
//! stores what changed. Nothing here starts an item on its own: that is [`start_check`], for the
//! coordinator's `start_task` (FR-004).
//!
//! Counts come from [`Occupancy`] alone, so a refusal, an admission and the board agree.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use super::kanban::Limits;
use super::message::Outcome;
use super::pr_monitor::{Ci, CiReason, PrState};

/// A phase an unended item is in (FR-001), in board order.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Waiting for `start_task`.
    Todo,
    /// The worker plans.
    Plan,
    /// The worker implements.
    Implement,
    /// The checks of its pull requests run.
    Ci,
    /// Green; waits for a review and its merge.
    ReviewShip,
}

impl Phase {
    /// Every phase, in board order.
    pub const ALL: [Self; 5] = [
        Self::Todo,
        Self::Plan,
        Self::Implement,
        Self::Ci,
        Self::ReviewShip,
    ];

    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Plan => "plan",
            Self::Implement => "implement",
            Self::Ci => "ci",
            Self::ReviewShip => "review_ship",
        }
    }

    /// The phase `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == text)
    }

    /// The name people and agents read.
    pub fn label(self) -> &'static str {
        match self {
            Self::Todo => "TODO",
            Self::Plan => "PLAN",
            Self::Implement => "IMPLEMENT",
            Self::Ci => "CI",
            Self::ReviewShip => "REVIEW/SHIP",
        }
    }
}

/// How an item ended (FR-001). It never changes again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Merged, or done without a pull request.
    Done,
    /// Its worker failed, or it was closed without its work being merged.
    Failed,
    /// Cancelled before it started.
    Cancelled,
    /// Rejected in the review.
    Rejected,
}

impl Ending {
    /// Every ending.
    pub const ALL: [Self; 4] = [Self::Done, Self::Failed, Self::Cancelled, Self::Rejected];

    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Rejected => "rejected",
        }
    }

    /// The ending `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.as_str() == text)
    }
}

/// Why an item moved or wants to (FR-005).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MoveCause {
    /// `start_task`.
    Started,
    /// `start_task` on an item with the fast-path label.
    FastPath,
    /// Its start failed; it is back in TODO.
    StartFailed,
    /// Its plan is recorded.
    Planned,
    /// Its pull requests are reported.
    Reported,
    /// Its checks passed.
    Green,
    /// Every pull request of it was merged.
    Merged,
    /// Its worker reported success without a pull request.
    DoneWithoutPr,
    /// The coordinator closed its unit.
    Closed,
    /// Its worker's session ended.
    SessionEnded,
    /// The user or the coordinator cancelled it.
    Cancelled,
    /// Its coordinator was removed.
    CoordinatorRemoved,
    /// A check failed: a bounce (FR-035).
    ChecksFailed,
    /// A reviewer asked for changes.
    ChangesRequested,
    /// A pull request conflicts with its base.
    Conflict,
    /// Its plan proved wrong.
    PlanInvalid,
    /// A pull request in REVIEW/SHIP got a new commit.
    NewHead,
}

impl MoveCause {
    /// Every cause.
    pub const ALL: [Self; 17] = [
        Self::Started,
        Self::FastPath,
        Self::StartFailed,
        Self::Planned,
        Self::Reported,
        Self::Green,
        Self::Merged,
        Self::DoneWithoutPr,
        Self::Closed,
        Self::SessionEnded,
        Self::Cancelled,
        Self::CoordinatorRemoved,
        Self::ChecksFailed,
        Self::ChangesRequested,
        Self::Conflict,
        Self::PlanInvalid,
        Self::NewHead,
    ];

    /// Whether the move it causes goes back: it goes first and may use the overflow (FR-014).
    pub fn is_return(self) -> bool {
        matches!(
            self,
            Self::ChecksFailed
                | Self::ChangesRequested
                | Self::Conflict
                | Self::PlanInvalid
                | Self::NewHead
        )
    }

    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::FastPath => "fast_path",
            Self::StartFailed => "start_failed",
            Self::Planned => "planned",
            Self::Reported => "reported",
            Self::Green => "green",
            Self::Merged => "merged",
            Self::DoneWithoutPr => "done_without_pr",
            Self::Closed => "closed",
            Self::SessionEnded => "session_ended",
            Self::Cancelled => "cancelled",
            Self::CoordinatorRemoved => "coordinator_removed",
            Self::ChecksFailed => "checks_failed",
            Self::ChangesRequested => "changes_requested",
            Self::Conflict => "conflict",
            Self::PlanInvalid => "plan_invalid",
            Self::NewHead => "new_head",
        }
    }

    /// The cause `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == text)
    }
}

/// Why an item is BLOCKED (FR-036). A mark, never a phase: the item keeps its phase and its slot.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BlockCause {
    /// A question of its worker is unanswered.
    Question,
    /// The item it waits for ended without being done.
    Dependency,
    /// Its project left the coordinator's selection (TODO only).
    ProjectUnselected,
    /// Its project left the registry (TODO only).
    ProjectRemoved,
    /// Its checks failed as often as the project allows; a user answers (FR-035).
    BounceLimit,
    /// Its worker failed.
    WorkerFailed,
    /// Its worker was stopped.
    WorkerStopped,
    /// Its workspace is gone.
    WorkspaceLost,
    /// A pull request of it was closed unmerged.
    PrClosed,
}

impl BlockCause {
    /// Every cause.
    pub const ALL: [Self; 9] = [
        Self::Question,
        Self::Dependency,
        Self::ProjectUnselected,
        Self::ProjectRemoved,
        Self::BounceLimit,
        Self::WorkerFailed,
        Self::WorkerStopped,
        Self::WorkspaceLost,
        Self::PrClosed,
    ];

    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Question => "question",
            Self::Dependency => "dependency",
            Self::ProjectUnselected => "project_unselected",
            Self::ProjectRemoved => "project_removed",
            Self::BounceLimit => "bounce_limit",
            Self::WorkerFailed => "worker_failed",
            Self::WorkerStopped => "worker_stopped",
            Self::WorkspaceLost => "workspace_lost",
            Self::PrClosed => "pr_closed",
        }
    }

    /// The cause `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == text)
    }
}

/// What an item that is not BLOCKED waits for, for display (FR-051). Derived, never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "cause", rename_all = "snake_case")]
pub enum WaitCause {
    /// A free slot in `phase`.
    Phase {
        /// The phase it waits to enter.
        phase: Phase,
    },
    /// Its checks run, or were not read since its report.
    Checks,
    /// Its pull request has no check.
    NoChecks,
    /// A check failed; its worker is told.
    ChecksFailed,
    /// GitHub could not be read.
    GithubUnreadable {
        /// Why.
        reason: CiReason,
    },
    /// The item it comes after is not far enough.
    Dependency,
}

/// The next phase an item is ready for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Want {
    /// The phase.
    pub to: Phase,
    /// Why.
    pub cause: MoveCause,
    /// Since when, Unix seconds: the waiting order of FR-008.
    pub since: i64,
}

/// An unended item's place on the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    /// Its phase.
    pub phase: Phase,
    /// When it entered it, Unix seconds.
    pub since: i64,
    /// Whether it is counted in its phase; false while it is paused for its dependency (FR-019).
    pub holds_slot: bool,
    /// The phase it is ready for and waits to enter.
    pub want: Option<Want>,
    /// Why it is BLOCKED; empty when it is not.
    pub blocks: BTreeSet<BlockCause>,
}

/// An item's state: an ended one has no pending move and no mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemState {
    /// In a phase.
    Open(Open),
    /// Over.
    Ended(Ending),
}

/// One task as the board's rules read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The task's id.
    pub id: String,
    /// The coordinator whose queue it is in.
    pub coordinator: String,
    /// The project whose board it is on.
    pub project: String,
    /// The item it comes after.
    pub after: Option<String>,
    /// Its place in its queue, 0 first.
    pub position: u32,
    /// How often failed checks returned it since it was last green or a user answered (FR-035).
    pub bounces: u32,
    /// Its state.
    pub state: ItemState,
}

impl Item {
    /// Its place on the board; none when it ended.
    pub fn open(&self) -> Option<&Open> {
        match &self.state {
            ItemState::Open(open) => Some(open),
            ItemState::Ended(_) => None,
        }
    }

    fn open_mut(&mut self) -> Option<&mut Open> {
        match &mut self.state {
            ItemState::Open(open) => Some(open),
            ItemState::Ended(_) => None,
        }
    }

    /// Its phase; none when it ended.
    pub fn phase(&self) -> Option<Phase> {
        self.open().map(|o| o.phase)
    }

    /// Puts it in `phase` with a slot, without a pending move.
    pub fn enter(&mut self, phase: Phase, now: i64) {
        let blocks = self.open().map(|o| o.blocks.clone()).unwrap_or_default();
        self.state = ItemState::Open(Open {
            phase,
            since: now,
            holds_slot: true,
            want: None,
            blocks,
        });
    }
}

/// The items of one tenant and the limits of its projects. It holds the unended items and every
/// ended one that an unended item comes after.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Board {
    /// The items.
    pub items: Vec<Item>,
    /// The limits per project; a project that is not in it has the built-in ones.
    pub limits: BTreeMap<String, Limits>,
    /// The most items in PLAN and IMPLEMENT over all projects, for new starts (FR-015).
    pub global_cap: u32,
}

impl Board {
    /// The item with `id`.
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    /// The limit of `phase` in `project`; none for TODO.
    pub fn limit(&self, project: &str, phase: Phase) -> Option<u32> {
        match self.limits.get(project) {
            Some(limits) => limits.of(phase),
            None => Limits::default().of(phase),
        }
    }

    /// Whether `phase` of `project` has room below its limit.
    fn has_room(&self, project: &str, phase: Phase) -> bool {
        self.limit(project, phase)
            .is_none_or(|limit| Occupancy::of(self).count(project, phase) < limit)
    }
}

/// The slots held per project and phase: the one place that counts (FR-010).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Occupancy(BTreeMap<(String, Phase), u32>);

impl Occupancy {
    /// The counts of `board`: every unended item that holds a slot, waiting and BLOCKED ones too.
    pub fn of(board: &Board) -> Self {
        let mut counts = BTreeMap::new();
        for item in &board.items {
            if let Some(open) = item.open().filter(|o| o.holds_slot) {
                *counts
                    .entry((item.project.clone(), open.phase))
                    .or_insert(0) += 1;
            }
        }
        Self(counts)
    }

    /// The slots held in `phase` of `project`.
    pub fn count(&self, project: &str, phase: Phase) -> u32 {
        self.0
            .get(&(project.to_owned(), phase))
            .copied()
            .unwrap_or(0)
    }

    /// The slots held in PLAN and IMPLEMENT over all projects: what the global cap bounds.
    pub fn active(&self) -> u32 {
        self.0
            .iter()
            .filter(|((_, phase), _)| matches!(phase, Phase::Plan | Phase::Implement))
            .map(|(_, count)| count)
            .sum()
    }
}

/// What has no room (FR-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Full {
    /// The phase the item would enter.
    Phase {
        /// The phase.
        phase: Phase,
        /// The slots held in it.
        count: u32,
        /// Its limit.
        limit: u32,
    },
    /// PLAN and IMPLEMENT over all projects.
    GlobalCap {
        /// The slots held.
        count: u32,
        /// The cap.
        limit: u32,
    },
}

impl Full {
    /// What a refusal says first: `PLAN is full (1/1)`. [`Full::read`] reads it back.
    pub fn text(&self) -> String {
        match self {
            Self::Phase {
                phase,
                count,
                limit,
            } => format!("{} is full ({count}/{limit})", phase.label()),
            Self::GlobalCap { count, limit } => {
                format!("{ALL_PROJECTS} is full ({count}/{limit})")
            }
        }
    }

    /// What the refusal `message` starts with, if it is one of [`Full::text`]. The daemon answers
    /// an agent with it: a refusal reaches the daemon as a code and a text, and a third field would
    /// be unreadable for a daemon of another version.
    pub fn read(message: &str) -> Option<Self> {
        let (what, rest) = message.split_once(" is full (")?;
        let (count, limit) = rest.split_once(')')?.0.split_once('/')?;
        let (count, limit) = (count.parse().ok()?, limit.parse().ok()?);
        if what == ALL_PROJECTS {
            return Some(Self::GlobalCap { count, limit });
        }
        let phase = Phase::ALL.into_iter().find(|p| p.label() == what)?;
        Some(Self::Phase {
            phase,
            count,
            limit,
        })
    }

    /// The `full` of a `no_capacity` for an agent (contracts/mcp-tools.md).
    pub fn value(&self) -> serde_json::Value {
        match self {
            Self::Phase {
                phase,
                count,
                limit,
            } => serde_json::json!({ "phase": phase.as_str(), "count": count, "limit": limit }),
            Self::GlobalCap { count, limit } => {
                serde_json::json!({ "global_cap": true, "count": count, "limit": limit })
            }
        }
    }
}

/// How a refusal names the global cap.
const ALL_PROJECTS: &str = "The global cap over PLAN and IMPLEMENT of all projects";

/// Why `start_task` refuses (FR-013, FR-017).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartRefusal {
    /// No such task in this queue.
    UnknownTask,
    /// It already started.
    TaskRunning,
    /// It ended.
    TaskFinished,
    /// It is BLOCKED.
    TaskBlocked,
    /// It comes after the named task, which is not in CI yet.
    TaskWaiting {
        /// The task it comes after.
        after: String,
    },
    /// Its project is outside the coordinator's selection.
    ProjectNotAssigned {
        /// The project.
        project: String,
    },
    /// No free slot.
    NoCapacity {
        /// What is full.
        full: Full,
    },
}

impl StartRefusal {
    /// The typed refusal code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownTask => "unknown_task",
            Self::TaskRunning => "task_running",
            Self::TaskFinished => "task_finished",
            Self::TaskBlocked => "task_blocked",
            Self::TaskWaiting { .. } => "task_waiting",
            Self::ProjectNotAssigned { .. } => "project_not_assigned",
            Self::NoCapacity { .. } => "no_capacity",
        }
    }
}

/// Whether the item `after` names is far enough for a dependent to start: in CI, in REVIEW/SHIP or
/// done (FR-017).
fn startable_after(board: &Board, after: &str) -> bool {
    board.item(after).is_some_and(|dep| match &dep.state {
        ItemState::Open(open) => open.phase >= Phase::Ci,
        ItemState::Ended(ending) => *ending == Ending::Done,
    })
}

/// Whether the dependency of `item` is ready (FR-019): there is none, it is DONE, or it holds a
/// slot in REVIEW/SHIP.
pub fn ready(board: &Board, item: &Item) -> bool {
    let Some(after) = &item.after else {
        return true;
    };
    board.item(after).is_some_and(|dep| match &dep.state {
        ItemState::Open(open) => open.phase == Phase::ReviewShip && open.holds_slot,
        ItemState::Ended(ending) => *ending == Ending::Done,
    })
}

/// Whether `coordinator` may start `task` now into `target`, PLAN or IMPLEMENT for a fast-path item
/// (FR-024). `selection` is its projects.
pub fn start_check(
    board: &Board,
    coordinator: &str,
    task: &str,
    selection: &[String],
    target: Phase,
) -> Result<Phase, StartRefusal> {
    let item = board
        .item(task)
        .filter(|i| i.coordinator == coordinator)
        .ok_or(StartRefusal::UnknownTask)?;
    let open = item.open().ok_or(StartRefusal::TaskFinished)?;
    if open.phase != Phase::Todo {
        return Err(StartRefusal::TaskRunning);
    }
    if !open.blocks.is_empty() {
        return Err(StartRefusal::TaskBlocked);
    }
    if let Some(after) = item.after.as_ref().filter(|a| !startable_after(board, a)) {
        return Err(StartRefusal::TaskWaiting {
            after: after.clone(),
        });
    }
    if !selection.contains(&item.project) {
        return Err(StartRefusal::ProjectNotAssigned {
            project: item.project.clone(),
        });
    }
    let held = Occupancy::of(board);
    let count = held.count(&item.project, target);
    if let Some(limit) = board.limit(&item.project, target).filter(|l| count >= *l) {
        return Err(StartRefusal::NoCapacity {
            full: Full::Phase {
                phase: target,
                count,
                limit,
            },
        });
    }
    if held.active() >= board.global_cap {
        return Err(StartRefusal::NoCapacity {
            full: Full::GlobalCap {
                count: held.active(),
                limit: board.global_cap,
            },
        });
    }
    Ok(target)
}

/// One pull request of an item, as last read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrFacts {
    /// Its repository's label.
    pub repository: String,
    /// Its number.
    pub number: u64,
    /// Open, merged or closed.
    pub state: PrState,
    /// Its checks.
    pub ci: Ci,
    /// Why `ci` is unknown.
    pub reason: Option<CiReason>,
    /// When the read of these facts started, Unix milliseconds; 0 before the first.
    pub facts_at: i64,
    /// Its head commit.
    pub head: String,
    /// The start of its newest check run, in a form that sorts by time; empty when it has none.
    pub checks_key: String,
    /// The latest review that asks for changes and still stands.
    pub changes_review: Option<String>,
    /// GitHub says that it conflicts with its base.
    pub conflict: bool,
}

impl PrFacts {
    /// How [`Evidence`] names it.
    pub fn key(&self) -> String {
        format!("{}#{}", self.repository, self.number)
    }
}

/// What already returned an item, for one pull request, kept per kind (FR-018).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrEvidence {
    /// The newest check start per head whose checks failed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub checks: BTreeMap<String, String>,
    /// The reviews that asked for changes.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub reviews: BTreeSet<String>,
    /// The heads that conflicted.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub conflicts: BTreeSet<String>,
    /// The head it last entered REVIEW/SHIP with: another one is a new commit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub green: Option<String>,
}

/// The `return_evidence` of an item, by [`PrFacts::key`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Evidence(pub BTreeMap<String, PrEvidence>);

impl Evidence {
    /// Adds `other`: an entry never replaces one of another kind; only `green` is overwritten.
    pub fn add(&mut self, other: Self) {
        for (pr, new) in other.0 {
            let held = self.0.entry(pr).or_default();
            held.checks.extend(new.checks);
            held.reviews.extend(new.reviews);
            held.conflicts.extend(new.conflicts);
            if new.green.is_some() {
                held.green = new.green;
            }
        }
    }

    fn of(&self, pr: &PrFacts) -> Option<&PrEvidence> {
        self.0.get(&pr.key())
    }

    /// Whether these failed checks of `pr` already returned the item: same head, no newer run.
    fn has_checks(&self, pr: &PrFacts) -> bool {
        self.of(pr)
            .and_then(|e| e.checks.get(&pr.head))
            .is_some_and(|held| pr.checks_key <= *held)
    }

    fn has_review(&self, pr: &PrFacts, review: &str) -> bool {
        self.of(pr).is_some_and(|e| e.reviews.contains(review))
    }

    fn has_conflict(&self, pr: &PrFacts) -> bool {
        self.of(pr).is_some_and(|e| e.conflicts.contains(&pr.head))
    }

    fn new_head(&self, pr: &PrFacts) -> bool {
        self.of(pr)
            .and_then(|e| e.green.as_ref())
            .is_some_and(|green| *green != pr.head)
    }
}

/// Where the worker of an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Worker {
    /// The item has none yet, or it runs.
    #[default]
    Running,
    /// It failed.
    Failed,
    /// Its session was stopped, and not by the board, which parks it.
    Stopped,
    /// Its workspace is gone.
    WorkspaceLost,
    /// The coordinator closed its unit.
    Closed,
}

/// What [`observe`] reads about one item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// A plan is recorded.
    pub plan: bool,
    /// A question of its worker is unanswered.
    pub open_question: bool,
    /// When the worker or the coordinator last reported its pull requests, Unix milliseconds.
    pub reported_at: Option<i64>,
    /// Its pull requests.
    pub prs: Vec<PrFacts>,
    /// Its worker.
    pub worker: Worker,
    /// The outcome of its worker's latest `done`.
    pub done: Option<Outcome>,
    /// Its plan was reported as wrong since it entered IMPLEMENT.
    pub plan_invalid: bool,
    /// What already returned it.
    pub evidence: Evidence,
    /// Its coordinator is gone.
    pub coordinator_removed: bool,
    /// Its project is outside its coordinator's selection.
    pub project_unselected: bool,
    /// Its project is gone from the registry.
    pub project_removed: bool,
}

/// What the checks of an item's pull requests say together (FR-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checks {
    /// Nothing is reported yet.
    NotReported,
    /// All passed, on facts read since the report.
    Green,
    /// Some run, or no read since the report is stored.
    Pending,
    /// A pull request has no check, and the project does not count that as green.
    NoChecks,
    /// One failed.
    Failed,
    /// GitHub could not be read.
    Unreadable(CiReason),
}

/// The latest pull request of every repository that has one (FR-018).
fn latest(prs: &[PrFacts]) -> Vec<&PrFacts> {
    let mut latest: BTreeMap<&str, &PrFacts> = BTreeMap::new();
    for pr in prs {
        let newest = latest.entry(&pr.repository).or_insert(pr);
        if pr.number > newest.number {
            *newest = pr;
        }
    }
    latest.into_values().collect()
}

/// What the checks of `facts` say. A failure wins over everything, then what is unknown.
pub fn checks(facts: &Facts, limits: &Limits) -> Checks {
    let Some(reported_at) = facts.reported_at else {
        return Checks::NotReported;
    };
    let latest = latest(&facts.prs);
    if latest.is_empty() {
        return Checks::NotReported;
    }
    let one = |pr: &PrFacts| match (pr.state, pr.ci) {
        (PrState::Merged, _) => Checks::Green,
        // A pull request closed unmerged is no finished work; the coordinator closes the unit.
        (PrState::Closed, _) => Checks::Pending,
        (PrState::Open, Ci::Unknown) => {
            Checks::Unreadable(pr.reason.unwrap_or(CiReason::Unavailable))
        }
        (PrState::Open, _) if pr.facts_at < reported_at => Checks::Pending,
        (PrState::Open, Ci::Failing) => Checks::Failed,
        (PrState::Open, Ci::Pending) => Checks::Pending,
        (PrState::Open, Ci::None) if limits.no_checks_green => Checks::Green,
        (PrState::Open, Ci::None) => Checks::NoChecks,
        (PrState::Open, Ci::Passing) => Checks::Green,
    };
    let rank = |c: &Checks| match c {
        Checks::Failed => 0,
        Checks::Unreadable(_) => 1,
        Checks::Pending => 2,
        Checks::NoChecks => 3,
        Checks::Green | Checks::NotReported => 4,
    };
    latest
        .into_iter()
        .map(one)
        .min_by_key(rank)
        .unwrap_or(Checks::NotReported)
}

/// What the facts of an item mean for it. Reading the same facts twice gives the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    /// It is over.
    pub ending: Option<(Ending, MoveCause)>,
    /// The phase it is ready for.
    pub want: Option<(Phase, MoveCause)>,
    /// Why it is BLOCKED.
    pub blocks: BTreeSet<BlockCause>,
    /// What its checks say.
    pub checks: Checks,
    /// What `want` rests on; the caller adds it to [`Facts::evidence`] when the item moves.
    pub evidence: Evidence,
    /// Its pull requests are reported again, but the read that judges them is missing or shows the
    /// failure that returned it. The worker is told, or waits; the item does not move.
    pub judged: Judged,
}

/// How a report of an item that returned stands (FR-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Judged {
    /// Nothing to judge, or something is new.
    #[default]
    Accepted,
    /// No read since the report.
    Unread,
    /// Checks that already returned the item still fail.
    StillFailed,
}

/// How a started item ends, if it does (the endings of FR-006). A pull request counts as unmerged
/// until a read says that it is merged.
fn ending(open: &Open, facts: &Facts) -> Option<(Ending, MoveCause)> {
    let succeeded = facts.done == Some(Outcome::Succeeded);
    let by_outcome = if succeeded {
        Ending::Done
    } else {
        Ending::Failed
    };
    if open.phase == Phase::Todo {
        return facts
            .coordinator_removed
            .then_some((Ending::Cancelled, MoveCause::CoordinatorRemoved));
    }
    let latest = latest(&facts.prs);
    let all_merged = latest.iter().all(|pr| pr.state == PrState::Merged)
        && facts.prs.iter().all(|pr| pr.state != PrState::Open);
    if !latest.is_empty() && all_merged {
        return Some((Ending::Done, MoveCause::Merged));
    }
    if facts.coordinator_removed {
        return Some((by_outcome, MoveCause::CoordinatorRemoved));
    }
    match facts.worker {
        // An unmerged pull request makes a closed unit a failure, whatever its worker reported.
        Worker::Closed if !latest.is_empty() => Some((Ending::Failed, MoveCause::Closed)),
        Worker::Closed => Some((by_outcome, MoveCause::Closed)),
        // Until workers are parked (M2), an item whose session ended is over, as before the board.
        Worker::Failed | Worker::Stopped | Worker::WorkspaceLost => {
            Some((Ending::Failed, MoveCause::SessionEnded))
        }
        Worker::Running
            if succeeded
                && latest.is_empty()
                && matches!(open.phase, Phase::Plan | Phase::Implement) =>
        {
            Some((Ending::Done, MoveCause::DoneWithoutPr))
        }
        Worker::Running => None,
    }
}

/// Why `item` is BLOCKED (FR-036).
fn blocks(board: &Board, item: &Item, open: &Open, facts: &Facts) -> BTreeSet<BlockCause> {
    let started = open.phase != Phase::Todo;
    let dependency_lost = item.after.as_ref().is_some_and(|after| {
        board.item(after).is_none_or(
            |dep| matches!(&dep.state, ItemState::Ended(ending) if *ending != Ending::Done),
        )
    });
    [
        (started && facts.open_question, BlockCause::Question),
        (dependency_lost, BlockCause::Dependency),
        (
            !started && facts.project_removed,
            BlockCause::ProjectRemoved,
        ),
        (
            !started && facts.project_unselected && !facts.project_removed,
            BlockCause::ProjectUnselected,
        ),
    ]
    .into_iter()
    .filter_map(|(holds, cause)| holds.then_some(cause))
    .collect()
}

/// What `facts` mean for `item` of `board` (FR-006, FR-018, FR-036); none for an ended item. It
/// reads levels, not edges: a restart or a replayed event changes nothing.
pub fn observe(board: &Board, item: &Item, facts: &Facts) -> Option<Observation> {
    let open = item.open()?;
    let built_in = Limits::default();
    let limits = board.limits.get(&item.project).unwrap_or(&built_in);
    let checks = checks(facts, limits);
    let want = match open.phase {
        Phase::Plan if facts.plan && !facts.open_question => {
            Some((Phase::Implement, MoveCause::Planned))
        }
        Phase::Implement if facts.reported_at.is_some() && !facts.prs.is_empty() => {
            Some((Phase::Ci, MoveCause::Reported))
        }
        Phase::Ci if checks == Checks::Green => Some((Phase::ReviewShip, MoveCause::Green)),
        _ => None,
    };
    Some(Observation {
        ending: ending(open, facts),
        want,
        blocks: blocks(board, item, open, facts),
        checks,
        evidence: Evidence::default(),
        judged: Judged::Accepted,
    })
}

/// One change [`absorb`] or [`settle`] made to an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// It moved.
    Moved {
        /// The item.
        item: String,
        /// The phase it left.
        from: Phase,
        /// The phase it is in now.
        to: Phase,
        /// Why.
        cause: MoveCause,
    },
    /// It ended.
    Ended {
        /// The item.
        item: String,
        /// The phase it left.
        from: Phase,
        /// How.
        ending: Ending,
        /// Why.
        cause: MoveCause,
    },
    /// It gave up its slot for its dependency, or has one again (FR-019).
    Slot {
        /// The item.
        item: String,
        /// Whether it holds one now.
        holds: bool,
    },
}

/// Puts `seen` into the item `id`: its ending, its marks and the phase it waits for. The time since
/// when it waits is kept while it waits for the same phase.
pub fn absorb(board: &mut Board, id: &str, seen: &Observation, now: i64) -> Option<Change> {
    let item = board.items.iter_mut().find(|i| i.id == id)?;
    let open = item.open_mut()?;
    if let Some((ending, cause)) = seen.ending {
        let from = open.phase;
        item.state = ItemState::Ended(ending);
        return Some(Change::Ended {
            item: id.to_owned(),
            from,
            ending,
            cause,
        });
    }
    open.blocks.clone_from(&seen.blocks);
    open.want = seen.want.map(|(to, cause)| match open.want {
        Some(held) if held.to == to => held,
        _ => Want {
            to,
            cause,
            since: now,
        },
    });
    None
}

/// Whether FR-019 pauses `item`: its own work is done, or it is in review, and the item it comes
/// after is not ready.
fn paused(board: &Board, item: &Item) -> bool {
    item.open().is_some_and(|open| {
        let waits_for_review =
            open.phase == Phase::ReviewShip || open.want.is_some_and(|w| w.to == Phase::ReviewShip);
        waits_for_review && !ready(board, item)
    })
}

/// Takes the slot from every paused item. One item without a slot in REVIEW/SHIP is not ready for
/// its own dependents, so this runs until nothing changes.
fn take_slots(board: &mut Board, changes: &mut Vec<Change>) {
    while let Some(at) = board
        .items
        .iter()
        .position(|i| i.open().is_some_and(|o| o.holds_slot) && paused(board, i))
    {
        let item = &mut board.items[at];
        let id = item.id.clone();
        if let Some(open) = item.open_mut() {
            open.holds_slot = false;
        }
        changes.push(Change::Slot {
            item: id,
            holds: false,
        });
    }
}

/// An item that waits, with what orders it (FR-008).
struct Waiting {
    at: usize,
    coordinator: String,
    position: u32,
    since: i64,
}

/// The first of `waiting`: the best queue position of each coordinator, the longest waiting of
/// these first.
fn first(waiting: Vec<Waiting>) -> Option<usize> {
    let mut best: BTreeMap<String, Waiting> = BTreeMap::new();
    for w in waiting {
        match best.get(&w.coordinator) {
            Some(held) if held.position <= w.position => {}
            _ => {
                best.insert(w.coordinator.clone(), w);
            }
        }
    }
    best.into_values()
        .min_by_key(|w| (w.since, w.position))
        .map(|w| w.at)
}

/// Every item of `board` that `since` says waits, grouped by the project and phase it waits for.
fn waiting(
    board: &Board,
    since: impl Fn(&Item, &Open) -> Option<(Phase, i64)>,
) -> BTreeMap<(String, Phase), Vec<Waiting>> {
    let mut groups: BTreeMap<_, Vec<Waiting>> = BTreeMap::new();
    for (at, item) in board.items.iter().enumerate() {
        let Some((phase, since)) = item.open().and_then(|open| since(item, open)) else {
            continue;
        };
        groups
            .entry((item.project.clone(), phase))
            .or_default()
            .push(Waiting {
                at,
                coordinator: item.coordinator.clone(),
                position: item.position,
                since,
            });
    }
    groups
}

/// The first waiting item of the first group with room.
fn admitted(board: &Board, groups: BTreeMap<(String, Phase), Vec<Waiting>>) -> Option<usize> {
    groups
        .into_iter()
        .filter(|((project, phase), _)| board.has_room(project, *phase))
        .find_map(|(_, group)| first(group))
}

/// Gives one slot back to an item whose dependency became ready, below the limit of its phase.
fn give_slot(board: &mut Board, changes: &mut Vec<Change>) -> bool {
    let groups = waiting(board, |item, open| {
        (!open.holds_slot && ready(board, item)).then_some((open.phase, open.since))
    });
    let Some(at) = admitted(board, groups) else {
        return false;
    };
    let id = board.items[at].id.clone();
    if let Some(open) = board.items[at].open_mut() {
        open.holds_slot = true;
    }
    changes.push(Change::Slot {
        item: id,
        holds: true,
    });
    true
}

/// Makes the first pending move its target admits. A BLOCKED item is passed over, and nothing
/// enters REVIEW/SHIP before its dependency is ready.
fn move_one(board: &mut Board, now: i64, changes: &mut Vec<Change>) -> bool {
    let groups = waiting(board, |item, open| {
        open.want
            .filter(|_| open.blocks.is_empty() && !paused(board, item))
            .map(|w| (w.to, w.since))
    });
    let Some(at) = admitted(board, groups) else {
        return false;
    };
    let item = &mut board.items[at];
    let Some((from, want)) = item.open().and_then(|o| Some((o.phase, o.want?))) else {
        return false;
    };
    item.enter(want.to, now);
    changes.push(Change::Moved {
        item: item.id.clone(),
        from,
        to: want.to,
        cause: want.cause,
    });
    true
}

/// Applies the pending moves until none is admissible and says what changed, in order. A phase
/// never gets an item at or over its limit, for any reason (FR-010, FR-019). It ends: each round
/// gives one slot back or makes one move, and a move clears its want.
pub fn settle(board: &mut Board, now: i64) -> Vec<Change> {
    let mut changes = Vec::new();
    loop {
        take_slots(board, &mut changes);
        if !give_slot(board, &mut changes) && !move_one(board, now, &mut changes) {
            return changes;
        }
    }
}

/// What an item that is not BLOCKED waits for, as the board shows it; none when nothing outside
/// its worker holds it.
pub fn wait_cause(board: &Board, item: &Item, checks: Checks) -> Option<WaitCause> {
    let open = item.open()?;
    if !open.blocks.is_empty() {
        return None;
    }
    if paused(board, item) || (!open.holds_slot && !ready(board, item)) {
        return Some(WaitCause::Dependency);
    }
    if let Some(want) = open.want {
        return Some(WaitCause::Phase { phase: want.to });
    }
    if !open.holds_slot {
        return Some(WaitCause::Phase { phase: open.phase });
    }
    match open.phase {
        Phase::Todo => item
            .after
            .as_ref()
            .is_some_and(|after| !startable_after(board, after))
            .then_some(WaitCause::Dependency),
        Phase::Ci => match checks {
            Checks::Pending => Some(WaitCause::Checks),
            Checks::NoChecks => Some(WaitCause::NoChecks),
            Checks::Failed => Some(WaitCause::ChecksFailed),
            Checks::Unreadable(reason) => Some(WaitCause::GithubUnreadable { reason }),
            Checks::Green | Checks::NotReported => None,
        },
        Phase::Plan | Phase::Implement | Phase::ReviewShip => None,
    }
}

/// Whether `item` needs a live worker session (FR-030).
pub fn wants_session(_item: &Item, _judged: Judged) -> bool {
    true
}

#[cfg(test)]
mod returns;
#[cfg(test)]
mod tests;
