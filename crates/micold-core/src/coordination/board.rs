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

pub use super::kanban::{Limits, Pace};
use super::message::Outcome;
use super::pr_monitor::{CheckLink, Ci, CiReason, PrState};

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
    /// Merged; its worker says whether the task is complete (#3159).
    Handoff,
}

impl Phase {
    /// Every phase, in board order.
    pub const ALL: [Self; 6] = [
        Self::Todo,
        Self::Plan,
        Self::Implement,
        Self::Ci,
        Self::ReviewShip,
        Self::Handoff,
    ];

    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Plan => "plan",
            Self::Implement => "implement",
            Self::Ci => "ci",
            Self::ReviewShip => "review_ship",
            Self::Handoff => "handoff",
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
            Self::Handoff => "HANDOFF",
        }
    }
}

/// How an item ended (FR-001). It never changes again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Merged and handed off, or done without a pull request.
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
    /// The start of its worker found no room; it is back in TODO.
    NoRoom,
    /// It was cancelled while its worker started.
    StartCancelled,
    /// It was put on hold while its worker started; it is back in TODO, on hold (#2956 FR-031).
    HeldAtStart,
    /// Its worker said that something is missing (#3060 FR-013); it is back in TODO without a worker.
    NotReady,
    /// Its plan is recorded.
    Planned,
    /// Its pull requests are reported.
    Reported,
    /// Its checks passed.
    Green,
    /// Every pull request of it was merged.
    Merged,
    /// Every pull request of it was merged, and its worker said that more follow (FR-039).
    PartMerged,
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
    /// The owner took the approval back (#3158); only an approval becomes void with it.
    Withdrawn,
    /// A pull request in REVIEW/SHIP got a new commit.
    NewHead,
    /// A pull request is behind its base, and the repository requires it up to date.
    Behind,
    /// A user rejected it and sent it back to TODO.
    RejectedToTodo,
    /// A user rejected it.
    Rejected,
    /// Its handoff says that work of the task is left (#3159): a return to IMPLEMENT.
    WorkLeft,
    /// Its worker's handoff report said that nothing of the task is left.
    HandedOff,
}

impl MoveCause {
    /// Every cause.
    pub const ALL: [Self; 28] = [
        Self::Started,
        Self::FastPath,
        Self::StartFailed,
        Self::NoRoom,
        Self::StartCancelled,
        Self::HeldAtStart,
        Self::NotReady,
        Self::Planned,
        Self::Reported,
        Self::Green,
        Self::Merged,
        Self::PartMerged,
        Self::DoneWithoutPr,
        Self::Closed,
        Self::SessionEnded,
        Self::Cancelled,
        Self::CoordinatorRemoved,
        Self::ChecksFailed,
        Self::ChangesRequested,
        Self::Conflict,
        Self::PlanInvalid,
        Self::Withdrawn,
        Self::NewHead,
        Self::Behind,
        Self::RejectedToTodo,
        Self::Rejected,
        Self::WorkLeft,
        Self::HandedOff,
    ];

    /// Whether the move it causes goes back: it goes first and may use the overflow (FR-014).
    pub fn is_return(self) -> bool {
        matches!(
            self,
            Self::ChecksFailed
                | Self::ChangesRequested
                | Self::Conflict
                | Self::PlanInvalid
                | Self::PartMerged
                | Self::NewHead
                | Self::Behind
                | Self::RejectedToTodo
                | Self::WorkLeft
        )
    }

    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::FastPath => "fast_path",
            Self::StartFailed => "start_failed",
            Self::NoRoom => "no_room",
            Self::StartCancelled => "start_cancelled",
            Self::HeldAtStart => "held_at_start",
            Self::NotReady => "not_ready",
            Self::Planned => "planned",
            Self::Reported => "reported",
            Self::Green => "green",
            Self::Merged => "merged",
            Self::PartMerged => "part_merged",
            Self::DoneWithoutPr => "done_without_pr",
            Self::Closed => "closed",
            Self::SessionEnded => "session_ended",
            Self::Cancelled => "cancelled",
            Self::CoordinatorRemoved => "coordinator_removed",
            Self::ChecksFailed => "checks_failed",
            Self::ChangesRequested => "changes_requested",
            Self::Conflict => "conflict",
            Self::PlanInvalid => "plan_invalid",
            Self::Withdrawn => "withdrawn",
            Self::NewHead => "new_head",
            Self::Behind => "behind",
            Self::RejectedToTodo => "rejected_to_todo",
            Self::Rejected => "rejected",
            Self::WorkLeft => "work_left",
            Self::HandedOff => "handed_off",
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
    /// The daemon of its worker's own pod is away for longer than a restart takes (#2915 FR-034).
    Unreachable,
    /// The next pod of its worker, which asks for more than the last one, finds no room (#2996
    /// FR-030); the size is the detail of the mark.
    WaitingForRoom,
    /// Its checks failed or it conflicts, and the user decides before its worker fixes it (#3072).
    GoAhead,
}

impl BlockCause {
    /// Every cause.
    pub const ALL: [Self; 12] = [
        Self::Question,
        Self::Dependency,
        Self::ProjectUnselected,
        Self::ProjectRemoved,
        Self::BounceLimit,
        Self::WorkerFailed,
        Self::WorkerStopped,
        Self::WorkspaceLost,
        Self::PrClosed,
        Self::Unreachable,
        Self::WaitingForRoom,
        Self::GoAhead,
    ];

    /// The causes that say that its worker is dead (#2904).
    pub const DEAD: [Self; 4] = [
        Self::WorkerFailed,
        Self::WorkerStopped,
        Self::WorkspaceLost,
        Self::Unreachable,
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
            Self::Unreachable => "unreachable",
            Self::WaitingForRoom => "waiting_for_room",
            Self::GoAhead => "go_ahead",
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
        /// Where it stands among the items of its project that wait for IMPLEMENT, 1 first
        /// (#2903); none for another phase.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<u32>,
    },
    /// Room on its machine for its worker to go on.
    Machine,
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
    /// The item it comes after is on hold, and not far enough.
    OnHoldDependency,
    /// The owner's approval.
    Decision,
    /// A review that GitHub requires.
    GithubReview,
    /// Another rule of GitHub, or a conflict it was returned for before.
    GithubRule,
    /// GitHub refused the merge: a user tries again, or the pull request changes.
    MergeRefused,
    /// Its pull request is a draft.
    Draft,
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

/// Whether an item is counted in its phase, and why not (#2956 research R1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Slot {
    /// It is counted.
    #[default]
    Taken,
    /// It gave its slot up until the item it comes after is ready (FR-019).
    Paused,
    /// A person put it on hold.
    OnHold,
    /// It was resumed and waits for all the room it needs.
    AfterHold {
        /// Since when, Unix seconds.
        since: i64,
    },
    /// It was taken back, as its worker was dead for [`DEAD_SECS`] (#2904): it takes none and moves
    /// nowhere but to TODO until its worker runs again.
    Released,
}

/// How long the worker of an item may be dead before the item gives its slot up, seconds (#2904
/// FR-001).
pub const DEAD_SECS: i64 = 900;

/// The mark of an item that runs before all others (#2956 FR-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirstMark {
    /// The higher one was marked later and goes first.
    pub order: u64,
}

/// How the last start of an item in TODO stands (#2956 FR-016).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartState {
    /// It can be tried.
    #[default]
    Ready,
    /// It failed: a person or the coordinator starts it, or marks it first again.
    Failed,
    /// The cluster had no space for its pod.
    NoSpace {
        /// When it is tried again, Unix seconds.
        next_try: i64,
    },
}

/// An unended item's place on the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    /// Its phase.
    pub phase: Phase,
    /// When it entered it, Unix seconds.
    pub since: i64,
    /// Whether it is counted in its phase.
    pub slot: Slot,
    /// The phase it is ready for and waits to enter.
    pub want: Option<Want>,
    /// Why it is BLOCKED; empty when it is not.
    pub blocks: BTreeSet<BlockCause>,
}

impl Open {
    /// Whether it is counted in its phase.
    pub fn holds_slot(&self) -> bool {
        self.slot == Slot::Taken
    }

    /// Whether a person put it on hold.
    pub fn on_hold(&self) -> bool {
        self.slot == Slot::OnHold
    }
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
    /// The most such returns before a user is asked: the value in force for this task (#3247).
    pub max_ci_bounces: u32,
    /// The user let its worker fix the failed checks of its pending return, which do not count as a
    /// bounce then (#3072 FR-020).
    pub uncounted: bool,
    /// Whether it skips PLAN (FR-024).
    pub fast_path: bool,
    /// The mark that it runs before all others.
    pub first: Option<FirstMark>,
    /// How its last start stands.
    pub start: StartState,
    /// How its last report stands, as [`absorb`] saw it.
    pub judged: Judged,
    /// Its worker waits for room on its machine to go on.
    pub machine_wait: bool,
    /// When the first cause of [`BlockCause::DEAD`] marked it since its worker last ran, Unix
    /// seconds.
    pub dead_since: Option<i64>,
    /// Its state.
    pub state: ItemState,
}

impl Item {
    /// The item `id` with nothing but `state`: no dependency, no mark, at position 0.
    pub fn new(id: &str, coordinator: &str, project: &str, state: ItemState) -> Self {
        Self {
            id: id.to_owned(),
            coordinator: coordinator.to_owned(),
            project: project.to_owned(),
            after: None,
            position: 0,
            bounces: 0,
            max_ci_bounces: Pace::default().max_ci_bounces,
            uncounted: false,
            fast_path: false,
            first: None,
            start: StartState::Ready,
            judged: Judged::Accepted,
            machine_wait: false,
            dead_since: None,
            state,
        }
    }

    /// Its place on the board; none when it ended.
    pub fn open(&self) -> Option<&Open> {
        match &self.state {
            ItemState::Open(open) => Some(open),
            ItemState::Ended(_) => None,
        }
    }

    /// Its state while it has not ended, to change.
    pub fn open_mut(&mut self) -> Option<&mut Open> {
        match &mut self.state {
            ItemState::Open(open) => Some(open),
            ItemState::Ended(_) => None,
        }
    }

    /// Its phase; none when it ended.
    pub fn phase(&self) -> Option<Phase> {
        self.open().map(|o| o.phase)
    }

    /// Puts it on hold: its slot is free and its first mark is gone. Whether anything changed; an
    /// ended item and one that is on hold do not (#2956 FR-001, FR-003).
    pub fn hold(&mut self) -> bool {
        let Some(open) = self.open_mut().filter(|o| !o.on_hold()) else {
            return false;
        };
        open.slot = Slot::OnHold;
        self.first = None;
        true
    }

    /// Takes the hold away: from `now` it waits for the room it needs; in TODO it needs none.
    pub fn resume(&mut self, now: i64) -> bool {
        let Some(open) = self.open_mut().filter(|o| o.on_hold()) else {
            return false;
        };
        open.slot = match open.phase {
            Phase::Todo => Slot::Taken,
            _ => Slot::AfterHold { since: now },
        };
        true
    }

    /// Puts it in `phase` with a slot, without a pending move, and forgets since when its worker is
    /// dead. One that is on hold stays on hold.
    pub fn enter(&mut self, phase: Phase, now: i64) {
        let blocks = self.open().map(|o| o.blocks.clone()).unwrap_or_default();
        let on_hold = self.open().is_some_and(Open::on_hold);
        self.judged = Judged::Accepted;
        self.uncounted = false;
        self.dead_since = None;
        self.state = ItemState::Open(Open {
            phase,
            since: now,
            slot: if on_hold { Slot::OnHold } else { Slot::Taken },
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
    /// The host room of the last look; none until the first one after a boot.
    pub rooms: Option<Rooms>,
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
}

/// The slots held per project and phase: the one place that counts (FR-010).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Occupancy(BTreeMap<(String, Phase), u32>);

impl Occupancy {
    /// The counts of `board`: every unended item that holds a slot, waiting and BLOCKED ones too.
    pub fn of(board: &Board) -> Self {
        let mut counts = BTreeMap::new();
        for item in &board.items {
            if let Some(open) = item.open().filter(|o| o.holds_slot()) {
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
    /// It is on hold (#2956 FR-006).
    OnHold,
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
    /// A task that runs first keeps the room (#2956 FR-017).
    KeptForFirst {
        /// That task.
        first: String,
    },
}

impl StartRefusal {
    /// The typed refusal code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownTask => "unknown_task",
            Self::TaskRunning => "task_running",
            Self::TaskFinished => "task_finished",
            Self::OnHold => "on_hold",
            Self::TaskBlocked => "task_blocked",
            Self::TaskWaiting { .. } => "task_waiting",
            Self::ProjectNotAssigned { .. } => "project_not_assigned",
            Self::NoCapacity { .. } => "no_capacity",
            Self::KeptForFirst { .. } => "kept_for_first",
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
        ItemState::Open(open) => {
            // In HANDOFF its work is merged, and it holds up nothing.
            open.phase == Phase::Handoff || open.phase == Phase::ReviewShip && open.holds_slot()
        }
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
    if let Some(refused) = start_refusal(board, coordinator, task, selection, target) {
        return Err(refused);
    }
    let kept = board
        .item(task)
        .and_then(|item| room::kept_from(board, item, target));
    match kept {
        Some(first) => Err(StartRefusal::KeptForFirst { first }),
        None => Ok(target),
    }
}

/// What [`start_check`] refuses but for the room a first task keeps; what is about room comes last.
fn start_refusal(
    board: &Board,
    coordinator: &str,
    task: &str,
    selection: &[String],
    target: Phase,
) -> Option<StartRefusal> {
    let barred = start_barred(board, coordinator, task, selection);
    barred.or_else(|| {
        let project = &board.item(task)?.project;
        full_for(board, project, target).map(|full| StartRefusal::NoCapacity { full })
    })
}

/// What [`start_refusal`] refuses whatever room there is.
fn start_barred(
    board: &Board,
    coordinator: &str,
    task: &str,
    selection: &[String],
) -> Option<StartRefusal> {
    let Some(item) = board.item(task).filter(|i| i.coordinator == coordinator) else {
        return Some(StartRefusal::UnknownTask);
    };
    let Some(open) = item.open() else {
        return Some(StartRefusal::TaskFinished);
    };
    if open.phase != Phase::Todo {
        return Some(StartRefusal::TaskRunning);
    }
    if open.on_hold() {
        return Some(StartRefusal::OnHold);
    }
    if !open.blocks.is_empty() {
        return Some(StartRefusal::TaskBlocked);
    }
    if let Some(after) = item.after.as_ref().filter(|a| !startable_after(board, a)) {
        return Some(StartRefusal::TaskWaiting {
            after: after.clone(),
        });
    }
    if !selection.contains(&item.project) {
        return Some(StartRefusal::ProjectNotAssigned {
            project: item.project.clone(),
        });
    }
    None
}

/// What has no free place for a start on `project` into `target`: the phase, else every project
/// together. `None` when there is room.
#[must_use]
pub fn full_for(board: &Board, project: &str, target: Phase) -> Option<Full> {
    let held = Occupancy::of(board);
    let count = held.count(project, target);
    if let Some(limit) = board.limit(project, target).filter(|l| count >= *l) {
        return Some(Full::Phase {
            phase: target,
            count,
            limit,
        });
    }
    (held.active() >= board.global_cap).then(|| Full::GlobalCap {
        count: held.active(),
        limit: board.global_cap,
    })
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
    /// The start of its newest failed check, in a form that sorts by time; empty when none failed.
    pub checks_key: String,
    /// The failed checks GitHub named, with their pages.
    pub checks: Vec<CheckLink>,
    /// A check of the head has no result yet, also beside one that failed.
    pub checks_unfinished: bool,
    /// The latest review that asks for changes and still stands.
    pub changes_review: Option<String>,
    /// GitHub says that it conflicts with its base.
    pub conflict: bool,
    /// GitHub has not said yet whether it conflicts.
    pub conflict_unknown: bool,
    /// Its base branch, once a read named it.
    pub base: Option<String>,
    /// GitHub says that it is behind a base it has to be up to date with.
    pub behind: bool,
    /// It is a draft.
    pub draft: bool,
    /// GitHub waits for a review.
    pub review_required: bool,
    /// Another rule of GitHub blocks its merge; also true of every draft.
    pub rule_blocks: bool,
    /// GitHub has not said whether a rule blocks its merge.
    pub rules_unknown: bool,
    /// The head it was merged at.
    pub merged_head: Option<String>,
}

impl PrFacts {
    /// How [`Evidence`] names it.
    pub fn key(&self) -> String {
        format!("{}#{}", self.repository, self.number)
    }

    /// Everything GitHub's answer to a merge can depend on: a refused request is sent again only
    /// when this changed (FR-044).
    pub fn fingerprint(&self) -> String {
        format!(
            "{} {:?} {} conflict={} behind={} draft={} review={} rule={}",
            self.head,
            self.ci,
            self.checks_key,
            self.conflict,
            self.behind,
            self.draft,
            self.review_required,
            self.rule_blocks
        )
    }
}

/// What already returned an item, for one pull request, kept per kind (FR-018).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrEvidence {
    /// The newest start of a failed check, per head.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub checks: BTreeMap<String, String>,
    /// The reviews that asked for changes.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub reviews: BTreeSet<String>,
    /// The heads that conflicted.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub conflicts: BTreeSet<String>,
    /// The heads that were behind their base. Before #3072 these were kept in `conflicts`.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub behind: BTreeSet<String>,
    /// The approvals whose merge a conflict or an old base refused.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub refused_merges: BTreeSet<String>,
    /// The head it last entered REVIEW/SHIP with: another one is a new commit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub green: Option<String>,
    /// The head it was last reported with, when a read of it judged the report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reported: Option<String>,
    /// Its merge took the item into HANDOFF (#3159): it does not again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub handed: bool,
    /// It merged with an earlier part of the task, after which more followed: the rules read it no
    /// more (FR-039). It returns nothing by itself.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub part: bool,
}

/// What a task's worker said about the pull requests that follow, and the last part that merged
/// (FR-039). The default is a task whose worker never said anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Follow {
    /// More pull requests follow the current part.
    pub more: bool,
    /// The worker said that more follows after its latest successful `done`, which counts no more.
    pub done_void: bool,
    /// How many parts merged with more to follow.
    pub parts: u32,
    /// When the last of them was handed back, Unix seconds.
    pub part_at: i64,
    /// Its pull requests, by [`PrFacts::key`]; none once the message after a resume told of them, or
    /// the worker reported one of the next part.
    pub merged: Vec<String>,
    /// The pull requests the worker itself reported, by [`PrFacts::key`].
    pub reported: BTreeSet<String>,
    /// Those that its latest `done` named and that are not the task's, by [`PrFacts::key`]: refused, and watched by
    /// nobody (#3061).
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub not_own: BTreeSet<String>,
}

impl Follow {
    /// The worker says with a report whether more follows.
    pub fn say(&mut self, more: bool) {
        self.more = more;
        self.done_void |= more;
    }

    /// The worker reports success: nothing follows.
    pub fn done(&mut self) {
        (self.more, self.done_void) = (false, false);
    }

    /// The worker reported the pull request `key`: it knows of every part that merged before.
    pub fn report(&mut self, key: &str) {
        self.reported.insert(key.to_owned());
        self.merged.clear();
    }

    /// The part of `merged` is over, and the task goes on.
    pub fn hand(&mut self, merged: &[String], now: i64) {
        self.more = false;
        self.parts += 1;
        self.part_at = now;
        self.merged = merged.to_vec();
    }
}

/// The `return_evidence` of an item, by [`PrFacts::key`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Evidence(pub BTreeMap<String, PrEvidence>);

impl Evidence {
    /// Adds `other`: an entry never replaces one of another kind; only `green` and `reported`
    /// are overwritten.
    pub fn add(&mut self, other: Self) {
        for (pr, new) in other.0 {
            let held = self.0.entry(pr).or_default();
            held.checks.extend(new.checks);
            held.reviews.extend(new.reviews);
            held.conflicts.extend(new.conflicts);
            held.behind.extend(new.behind);
            held.refused_merges.extend(new.refused_merges);
            if new.green.is_some() {
                held.green = new.green;
            }
            if new.reported.is_some() {
                held.reported = new.reported;
            }
            held.handed |= new.handed;
            held.part |= new.part;
        }
    }

    /// Takes out the conflicts of `gone`; its commits that are behind their base stay known as that.
    pub fn forget(&mut self, gone: &Self) {
        for (pr, gone) in &gone.0 {
            if let Some(held) = self.0.get_mut(pr) {
                held.conflicts.retain(|head| !gone.conflicts.contains(head));
                held.behind.extend(gone.behind.iter().cloned());
            }
        }
    }

    /// Whether something in it returned the item: `green` and `reported` did not.
    pub fn returned(&self) -> bool {
        self.0.values().any(|e| {
            !(e.checks.is_empty()
                && e.reviews.is_empty()
                && e.conflicts.is_empty()
                && e.behind.is_empty()
                && e.refused_merges.is_empty())
        })
    }

    /// Whether the pull request `key` merged with an earlier part (FR-039).
    pub fn in_earlier_part(&self, key: &str) -> bool {
        self.0.get(key).is_some_and(|e| e.part)
    }

    /// Whether some part of the task merged with more to follow.
    pub fn any_part(&self) -> bool {
        self.0.values().any(|e| e.part)
    }

    /// The entries that put the pull requests `keys` into an earlier part.
    pub fn earlier_part(keys: &[String]) -> Self {
        let entry = || PrEvidence {
            part: true,
            ..PrEvidence::default()
        };
        Self(keys.iter().map(|key| (key.clone(), entry())).collect())
    }

    fn of(&self, pr: &PrFacts) -> Option<&PrEvidence> {
        self.0.get(&pr.key())
    }

    /// Whether the merge of `pr` already took the item into HANDOFF.
    pub fn has_handed(&self, pr: &PrFacts) -> bool {
        self.of(pr).is_some_and(|e| e.handed)
    }

    /// Whether these failed checks of `pr` already returned the item: same head, no newer run.
    pub fn has_checks(&self, pr: &PrFacts) -> bool {
        self.of(pr)
            .and_then(|e| e.checks.get(&pr.head))
            .is_some_and(|held| pr.checks_key <= *held)
    }

    /// Whether the head of `pr` changed since the report: failed checks of it that are known are of
    /// a commit the branch went back to, and no report was refused for them.
    fn reset_since_report(&self, pr: &PrFacts) -> bool {
        self.of(pr)
            .and_then(|e| e.reported.as_ref())
            .is_some_and(|reported| *reported != pr.head)
    }

    fn has_review(&self, pr: &PrFacts, review: &str) -> bool {
        self.of(pr).is_some_and(|e| e.reviews.contains(review))
    }

    /// Whether a conflict of the head of `pr` already reached the worker.
    pub fn has_conflict(&self, pr: &PrFacts) -> bool {
        self.of(pr).is_some_and(|e| e.conflicts.contains(&pr.head))
    }

    /// Whether being behind, or a conflict, of the head of `pr` already returned the item.
    fn has_behind(&self, pr: &PrFacts) -> bool {
        self.has_conflict(pr) || self.of(pr).is_some_and(|e| e.behind.contains(&pr.head))
    }

    /// Whether the approval `decision` already ended for a conflict or an old base of `pr`.
    fn has_refused(&self, pr: &PrFacts, decision: &str) -> bool {
        self.of(pr)
            .is_some_and(|e| e.refused_merges.contains(decision))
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

/// The machine of a worker (#2904 FR-018); what [`Worker`] says still holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Machine {
    /// It answers, or nothing says that it does not.
    #[default]
    Answers,
    /// The worker's own pod is there and cannot be reached.
    Unreachable,
    /// The daemon without a pod of its own that the worker runs on is offline for too long.
    Away {
        /// The board stopped the worker's session, because its item did not need it.
        parked: bool,
    },
    /// Nothing is known now: a mark that is there stays, and none is added.
    Unknown,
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
    /// The machine its worker is on.
    pub machine: Machine,
    /// Its worker was dead and runs again (#2904 R4).
    pub back: bool,
    /// The size of its worker's next pod, which is larger and finds no room; its machine is not
    /// [`Machine::Unreachable`] then.
    pub waits_for_room: Option<String>,
    /// It has no unit: when it is started, its worker starts, or was claimed and nothing more.
    pub no_unit: bool,
    /// The outcome of its worker's latest `done`.
    pub done: Option<Outcome>,
    /// Its plan was reported as wrong since it entered IMPLEMENT.
    pub plan_invalid: bool,
    /// What already returned it.
    pub evidence: Evidence,
    /// Its worker said that more pull requests follow the current part (FR-039).
    pub more_follows: bool,
    /// What is remembered of its failed checks and conflicts.
    pub trouble: TroubleRecord,
    /// The user decides before its worker fixes failed checks or a conflict: the auto-fix value in
    /// force is OFF (#3072).
    pub ask_first: bool,
    /// When it is looked at, Unix seconds.
    pub now: i64,
    /// It was on hold, and its worker is still to be told that it goes on and what happened.
    pub resuming: bool,
    /// Its coordinator is gone.
    pub coordinator_removed: bool,
    /// Its project is outside its coordinator's selection.
    pub project_unselected: bool,
    /// Its project is gone from the registry.
    pub project_removed: bool,
    /// Its project merges without an approval of the owner (FR-049).
    pub approval_off: bool,
    /// What was decided about it, void and finished decisions too.
    pub decisions: Vec<Decision>,
    /// The handoff report its worker gave in the phase it is in.
    pub handoff: Option<Handoff>,
    /// Its worker can be asked for a hand-off (#3159): the task started with a flow. Without that
    /// it is Done as soon as its work is.
    pub hands_off: bool,
    /// The hand-off it waits for is over, reported or given up.
    pub handoff_over: bool,
    /// Its pull requests whose report was refused for a missing step, as long as that stands (#3061).
    pub refused: BTreeSet<String>,
}

impl Facts {
    /// The decision that holds; at most one does (FR-041).
    pub fn decision(&self) -> Option<&Decision> {
        self.decisions.iter().find(|d| d.open)
    }

    /// The decision that lets the runtime merge. Its own one counts only while the project needs no
    /// approval: switched on, the owner decides (FR-049).
    fn approval(&self) -> Option<&Decision> {
        self.decision().filter(|d| {
            d.kind == DecisionKind::Approve || d.kind == DecisionKind::Auto && self.approval_off
        })
    }

    /// Whether a decision, void or not, holds the merge of `pr` at the head it was merged at
    /// (FR-047).
    fn merged_by_runtime(&self, pr: &PrFacts) -> bool {
        let head = pr.merged_head.as_ref().unwrap_or(&pr.head);
        self.decisions
            .iter()
            .filter_map(|d| d.entry(pr))
            .any(|e| e.result == Some(PrResult::Merged) && e.head == *head)
    }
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
pub fn latest(prs: &[PrFacts]) -> Vec<&PrFacts> {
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
    /// They are green because each of its pull requests has a check that passed, or is merged: never
    /// for a missing check, which may only not be there yet (BUG-2936).
    pub passed: bool,
    /// What `want` rests on; the caller adds it to [`Facts::evidence`] when the item moves.
    pub evidence: Evidence,
    /// Its pull requests are reported again, but the read that judges them is missing or shows the
    /// failure that returned it. The worker is told, or waits; the item does not move.
    pub judged: Judged,
    /// The open approval is void: the item leaves REVIEW/SHIP, now or when there is room (FR-042).
    pub void: Option<MoveCause>,
    /// The failed checks and conflicts a return gives its worker, for [`TroubleRecord::moved`].
    pub given: Given,
    /// The user let its worker fix them, so the return does not count as a bounce.
    pub uncounted: bool,
    /// [`Facts::trouble`] as it is after this look, without the move.
    pub record: TroubleRecord,
    /// The conflicts its worker hears of at work; the caller adds them to [`Facts::evidence`].
    pub tell_conflict: Evidence,
    /// The conflicts that are gone, for [`Evidence::forget`].
    pub forget: Evidence,
    /// How its wait for the user's go-ahead ended with this look.
    pub hold_ended: Option<HoldEnd>,
    /// [`Facts::back`].
    pub back: bool,
    /// The pull requests of the part that is over with this look, with more to follow (FR-039).
    pub part: Vec<String>,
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
    /// Its worker knows of the conflict, and it is still there.
    StillConflicts,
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
    // In HANDOFF only its report ends it, or that none can come any more.
    if open.phase == Phase::Handoff {
        let report = facts.handoff.as_ref();
        let over = match report {
            Some(report) => report.changes_needed.is_empty(),
            None => facts.handoff_over,
        };
        return (over || nobody_to_ask(facts)).then_some((Ending::Done, MoveCause::HandedOff));
    }
    let latest = latest(&facts.prs);
    // An older pull request still open holds the item back, unless the runtime merged the newer.
    // One that came back from HANDOFF for more work goes on when its worker says so, or merges
    // another.
    let refused = held_by_refusal(open, facts);
    if handoff::all_merged(facts) && !refused {
        let at_work = matches!(open.phase, Phase::Plan | Phase::Implement);
        if !at_work || handoff::merged_anew(facts) || succeeded || nobody_to_ask(facts) {
            return Some((Ending::Done, MoveCause::Merged));
        }
    }
    if open.phase == Phase::ReviewShip
        && facts
            .decision()
            .is_some_and(|d| d.kind == DecisionKind::RejectClose)
    {
        return Some((Ending::Rejected, MoveCause::Rejected));
    }
    if facts.coordinator_removed && facts.no_unit {
        // Nothing worked on it yet, as in TODO.
        return Some((Ending::Cancelled, MoveCause::CoordinatorRemoved));
    }
    if facts.coordinator_removed {
        return Some((by_outcome, MoveCause::CoordinatorRemoved));
    }
    match facts.worker {
        // An unmerged pull request makes a closed unit a failure, whatever its worker reported.
        Worker::Closed if !latest.is_empty() => Some((Ending::Failed, MoveCause::Closed)),
        Worker::Closed => Some((by_outcome, MoveCause::Closed)),
        // A worker that failed or was stopped is a mark, no end; its success before that counts.
        Worker::Running | Worker::Failed | Worker::Stopped | Worker::WorkspaceLost => {
            // With every part merged, it may still wait for room in IMPLEMENT (FR-039).
            let parts = facts.evidence.any_part();
            let working = matches!(open.phase, Phase::Plan | Phase::Implement);
            let cause = if parts {
                MoveCause::Merged
            } else {
                MoveCause::DoneWithoutPr
            };
            let ends = succeeded && !refused && latest.is_empty() && (working || parts);
            ends.then_some((Ending::Done, cause))
        }
    }
}

/// Whether no worker is left to ask for a hand-off.
fn nobody_to_ask(facts: &Facts) -> bool {
    facts.worker == Worker::Closed || facts.coordinator_removed || facts.no_unit
}

/// Whether a refused report keeps an item in PLAN or IMPLEMENT (#3061 FR-007): it takes no place in CI and
/// does not end by itself. In CI and later one holds nothing.
fn held_by_refusal(open: &Open, facts: &Facts) -> bool {
    !facts.refused.is_empty() && matches!(open.phase, Phase::Plan | Phase::Implement)
}

/// The facts the rules read, without the pull requests of earlier parts; and those of a part that is
/// over now with more to follow, which is read no more either (FR-039). A user's rejection goes
/// before that.
fn current_part(open: &Open, facts: &Facts) -> (Facts, Vec<String>) {
    let mut current = facts.clone();
    current
        .prs
        .retain(|pr| !facts.evidence.in_earlier_part(&pr.key()));
    let rejected = matches!(
        facts.decision().map(|d| d.kind),
        Some(DecisionKind::RejectClose | DecisionKind::RejectTodo)
    );
    if open.phase == Phase::Todo
        || !current.more_follows
        || rejected
        || !handoff::all_merged(&current)
    {
        return (current, Vec::new());
    }
    let part: Vec<String> = current.prs.iter().map(PrFacts::key).collect();
    current.prs.clear();
    (current.reported_at, current.more_follows) = (None, false);
    current.evidence.add(Evidence::earlier_part(&part));
    (current, part)
}

/// Why `item` is BLOCKED (FR-036).
fn blocks(
    board: &Board,
    item: &Item,
    open: &Open,
    facts: &Facts,
    record: &TroubleRecord,
    judged: Judged,
) -> BTreeSet<BlockCause> {
    let started = open.phase != Phase::Todo;
    let dependency_lost = item.after.as_ref().is_some_and(|after| {
        board.item(after).is_none_or(
            |dep| matches!(&dep.state, ItemState::Ended(ending) if *ending != Ending::Done),
        )
    });
    // A pod's row stands beside the end of its worker; of a shared machine the end tells more.
    let runs = facts.worker == Worker::Running;
    let marked = open.blocks.contains(&BlockCause::Unreachable);
    let away = match facts.machine {
        Machine::Answers => false,
        Machine::Unreachable => true,
        Machine::Away { parked } => runs && (!parked || marked || needs_worker(item, judged)),
        Machine::Unknown => runs && marked,
    };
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
        // Set by the return that reaches the limit; it holds until the count is reset.
        (
            item.bounces > 0 && open.blocks.contains(&BlockCause::BounceLimit),
            BlockCause::BounceLimit,
        ),
        (
            started && facts.worker == Worker::Failed,
            BlockCause::WorkerFailed,
        ),
        (
            started && facts.worker == Worker::Stopped,
            BlockCause::WorkerStopped,
        ),
        (
            started && facts.worker == Worker::WorkspaceLost,
            BlockCause::WorkspaceLost,
        ),
        (
            started
                && latest(&facts.prs)
                    .iter()
                    .any(|pr| pr.state == PrState::Closed),
            BlockCause::PrClosed,
        ),
        (started && away, BlockCause::Unreachable),
        (
            started && facts.waits_for_room.is_some(),
            BlockCause::WaitingForRoom,
        ),
        (record.stopped().is_some(), BlockCause::GoAhead),
    ]
    .into_iter()
    .filter_map(|(holds, cause)| holds.then_some(cause))
    .collect()
}

/// The latest pull requests of `facts` that are open and were read since the report.
fn fresh(facts: &Facts) -> Vec<&PrFacts> {
    latest(&facts.prs)
        .into_iter()
        .filter(|pr| pr.state == PrState::Open && is_fresh(facts, pr))
        .collect()
}

/// Whether `pr` was read since the report.
fn is_fresh(facts: &Facts, pr: &PrFacts) -> bool {
    pr.facts_at >= facts.reported_at.unwrap_or(0)
}

/// Whether an open pull request of an item in REVIEW/SHIP has another commit than the one it came
/// with or was approved at.
fn has_new_head(facts: &Facts) -> bool {
    let approval = facts.approval();
    let unseen =
        |pr: &PrFacts| approval.is_some_and(|d| d.entry(pr).is_none_or(|e| e.head != pr.head));
    let new = |pr: &&PrFacts| facts.evidence.new_head(pr) || unseen(pr);
    fresh(facts).iter().any(new)
}

/// The review of `pr` that asks for changes and did not return the item yet.
fn new_review<'a>(facts: &Facts, pr: &'a PrFacts) -> Option<&'a String> {
    let review = pr.changes_review.as_ref();
    review.filter(|review| !facts.evidence.has_review(pr, review))
}

/// The return of an item in CI or REVIEW/SHIP because of the `given` trouble, a review or an old
/// base, with everything it rests on, so that nothing of it returns the item again (FR-018). While
/// it is `stopped` for the user's go-ahead an old base does not return it (#3072 FR-016).
fn returning(
    phase: Phase,
    facts: &Facts,
    given: &Given,
    stopped: bool,
) -> Option<(Phase, MoveCause, Evidence)> {
    // What the hold remembers counts before the first read since the report too.
    let open = |pr: &&PrFacts| pr.state == PrState::Open;
    let prs = latest(&facts.prs).into_iter().filter(open);
    let approval = facts.approval().filter(|_| phase == Phase::ReviewShip);
    let mut found = Evidence::default();
    let mut first: Option<MoveCause> = None;
    for pr in prs {
        let mut new = PrEvidence::default();
        let mut causes = Vec::new();
        let read = is_fresh(facts, pr);
        let wrong = given.trouble.0.get(&pr.key()).filter(|_| given.cleared);
        if let Some(key) = wrong.and_then(|t| t.checks_key.clone()) {
            new.checks.insert(pr.head.clone(), key);
            causes.push(MoveCause::ChecksFailed);
        }
        if let Some(review) = new_review(facts, pr).filter(|_| read) {
            new.reviews.insert(review.clone());
            causes.push(MoveCause::ChangesRequested);
        }
        // GitHub refuses the merge of either. A known one still ends each approval once (FR-044).
        let merges = phase == Phase::ReviewShip && (approval.is_some() || facts.approval_off);
        let behind_known = approval.map_or_else(
            || facts.evidence.has_behind(pr),
            |d| facts.evidence.has_refused(pr, &d.id),
        );
        let refused = if wrong.is_some_and(|t| t.conflict) {
            new.conflicts.insert(pr.head.clone());
            Some(MoveCause::Conflict)
        } else if read && pr.behind && !pr.conflict && merges && !behind_known && !stopped {
            new.behind.insert(pr.head.clone());
            Some(MoveCause::Behind)
        } else {
            None
        };
        if let Some(cause) = refused {
            new.refused_merges.extend(approval.map(|d| d.id.clone()));
            causes.push(cause);
        }
        if !causes.is_empty() {
            found.0.insert(pr.key(), new);
        }
        // `MoveCause` lists them in this order: failed checks count as a bounce, so they win.
        first = first.into_iter().chain(causes).min();
    }
    first.map(|cause| (Phase::Implement, cause, found))
}

/// How the report of an item in IMPLEMENT stands. Only one that returned before is judged; the
/// first report goes to CI unread.
fn judge(facts: &Facts) -> Judged {
    let Some(reported_at) = facts.reported_at.filter(|_| facts.evidence.returned()) else {
        return Judged::Accepted;
    };
    let unread = |pr: &&PrFacts| pr.state == PrState::Open && pr.facts_at < reported_at;
    if latest(&facts.prs).iter().any(unread) {
        return Judged::Unread;
    }
    let still = |pr: &&PrFacts| pr.ci == Ci::Failing && facts.evidence.has_checks(pr);
    if fresh(facts).iter().any(still) {
        return Judged::StillFailed;
    }
    // A conflict that GitHub computes anew is not gone.
    let still =
        |pr: &&PrFacts| (pr.conflict || pr.conflict_unknown) && facts.evidence.has_conflict(pr);
    if fresh(facts).iter().any(still) {
        return Judged::StillConflicts;
    }
    Judged::Accepted
}

/// The heads of the fresh pull requests of `facts`, each as `entry` keeps it.
fn heads(facts: &Facts, entry: impl Fn(String) -> PrEvidence) -> Evidence {
    let prs = fresh(facts).into_iter();
    Evidence(prs.map(|pr| (pr.key(), entry(pr.head.clone()))).collect())
}

/// The heads an item enters REVIEW/SHIP with.
fn green_heads(facts: &Facts) -> Evidence {
    heads(facts, |head| PrEvidence {
        green: Some(head),
        ..PrEvidence::default()
    })
}

/// The heads an item enters CI with.
fn reported_heads(facts: &Facts) -> Evidence {
    heads(facts, |head| PrEvidence {
        reported: Some(head),
        ..PrEvidence::default()
    })
}

/// What `facts` mean for `item` of `board` (FR-006, FR-018, FR-036); none for an ended item. It
/// reads levels, not edges: a restart or a replayed event changes nothing.
pub fn observe(board: &Board, item: &Item, facts: &Facts) -> Option<Observation> {
    let open = item.open()?;
    let built_in = Limits::default();
    let limits = board.limits.get(&item.project).unwrap_or(&built_in);
    let merging = facts.decision().is_some_and(|d| d.merging);
    // Nothing is handed back while a merge is under way.
    let (current, part) = match merging {
        true => (facts.clone(), Vec::new()),
        false => current_part(open, facts),
    };
    let facts = &current;
    let checks = checks(facts, limits);
    let passed = checks == Checks::Green
        && latest(&facts.prs)
            .iter()
            .all(|pr| pr.state == PrState::Merged || pr.ci == Ci::Passing);
    let mut evidence = Evidence::default();
    let mut judged = Judged::Accepted;
    let decided = facts
        .decision()
        // Changes may be asked for while the checks still run (#3178).
        .filter(|d| {
            open.phase == Phase::ReviewShip
                || (open.phase == Phase::Ci && d.kind == DecisionKind::Changes)
        })
        .map(|d| d.kind);
    if merging {
        // Whatever arrives now is stored and applies once the result of the merge is read.
        return Some(Observation {
            ending: None,
            want: None,
            blocks: blocks(board, item, open, facts, &facts.trouble, judged),
            checks,
            passed,
            evidence,
            judged,
            void: None,
            given: Given::default(),
            uncounted: false,
            record: facts.trouble.clone(),
            tell_conflict: Evidence::default(),
            forget: cleared(facts),
            hold_ended: None,
            back: facts.back,
            part,
        });
    }
    // A held item is only looked at: nobody asked for its end, and its approval stands until it is
    // resumed (#2956 FR-008, FR-010).
    let held = open.on_hold();
    // A held item does not end for the word of a `done` alone (#2956 FR-008).
    let without_pr = |e: &(Ending, MoveCause)| {
        matches!(e.1, MoveCause::DoneWithoutPr | MoveCause::Merged) && facts.prs.is_empty()
    };
    let over = ending(open, facts).filter(|e| !(held && without_pr(e)));
    // Its work is done and a worker can still say whether the task is: HANDOFF comes first (#3159).
    let hand_over = over.filter(|(ending, _)| {
        *ending == Ending::Done
            && open.phase != Phase::Handoff
            && facts.hands_off
            && !nobody_to_ask(facts)
    });
    let hands_off = hand_over.is_some();
    let ending = over.filter(|_| !hands_off);
    // A new commit in REVIEW/SHIP goes first: its checks and reviews are judged in CI.
    let changes = decided == Some(DecisionKind::Changes);
    let new_head = open.phase == Phase::ReviewShip && !changes && has_new_head(facts);
    let mut record = facts.trouble.clone();
    let given = match open.phase {
        phase @ (Phase::Ci | Phase::ReviewShip)
            if !new_head && decided != Some(DecisionKind::RejectTodo) =>
        {
            let reviewed = || {
                fresh(facts)
                    .iter()
                    .any(|pr| new_review(facts, pr).is_some())
            };
            record.judge(
                facts,
                trouble_now(phase, facts),
                held,
                changes || reviewed(),
            )
        }
        _ => Given::default(),
    };
    // In CI or REVIEW/SHIP with every pull request in an earlier part: it goes back (FR-039).
    let part_over = matches!(open.phase, Phase::Ci | Phase::ReviewShip)
        && facts.prs.is_empty()
        && facts.evidence.any_part();
    if ending.is_some() || !matches!(open.phase, Phase::Ci | Phase::ReviewShip) || new_head {
        record.hold = None;
    }
    if hands_off {
        record.hold = None;
    }
    let stopped = record.stopped().is_some();
    let waited = facts.trouble.stopped().filter(|_| !stopped);
    let hold_ended = waited.map(|hold| {
        if ending.is_some() || hands_off || decided == Some(DecisionKind::RejectTodo) {
            HoldEnd::Ended
        } else {
            HoldEnd::of(hold, facts, &given.trouble)
        }
    });
    let want = match open.phase {
        _ if hands_off => {
            evidence = handoff::handed(facts);
            hand_over.map(|(_, cause)| (Phase::Handoff, cause))
        }
        Phase::Handoff => facts
            .handoff
            .as_ref()
            .filter(|h| !h.changes_needed.is_empty())
            .map(|_| (Phase::Implement, MoveCause::WorkLeft)),
        _ if part_over && decided != Some(DecisionKind::RejectTodo) => {
            Some((Phase::Implement, MoveCause::PartMerged))
        }
        _ if changes => {
            if given.cleared {
                evidence = given.trouble.evidence();
            }
            Some((Phase::Implement, MoveCause::ChangesRequested))
        }
        _ if decided == Some(DecisionKind::RejectTodo) => {
            Some((Phase::Todo, MoveCause::RejectedToTodo))
        }
        Phase::Plan if facts.plan && !facts.open_question => {
            Some((Phase::Implement, MoveCause::Planned))
        }
        Phase::Implement if facts.plan_invalid => Some((Phase::Plan, MoveCause::PlanInvalid)),
        Phase::Implement if facts.reported_at.is_some() && !facts.prs.is_empty() => {
            judged = judge(facts);
            evidence = reported_heads(facts);
            (judged == Judged::Accepted).then_some((Phase::Ci, MoveCause::Reported))
        }
        Phase::ReviewShip if new_head => Some((Phase::Ci, MoveCause::NewHead)),
        phase @ (Phase::Ci | Phase::ReviewShip) => {
            if let Some((to, cause, found)) = returning(phase, facts, &given, stopped) {
                evidence = found;
                Some((to, cause))
            } else if phase == Phase::Ci && checks == Checks::Green && !stopped {
                evidence = green_heads(facts);
                Some((Phase::ReviewShip, MoveCause::Green))
            } else {
                None
            }
        }
        _ => None,
    };
    let approval = facts.approval().filter(|_| !held);
    let blocks = blocks(board, item, open, facts, &record, judged);
    let mut tell_conflict = Evidence::default();
    // A conflict during the work (#3072 FR-009). One that nobody can be told of now stays new.
    let at_work = open.phase == Phase::Implement
        && !held
        && ending.is_none()
        && want.is_none()
        && judged != Judged::Unread
        && !blocks.contains(&BlockCause::BounceLimit);
    let conflicts = Some(untold_conflicts(facts)).filter(|c| at_work && !c.is_empty());
    if let Some(conflicts) = conflicts {
        tell_conflict = conflicts.evidence();
        // The mark goes with this look: the answer about the failed checks tells of the return.
        let answered =
            open.blocks.contains(&BlockCause::BounceLimit) && facts.reported_at.is_none();
        record.tell(conflicts, facts.resuming || answered);
    }
    let want = want.filter(|(to, _)| *to != Phase::Ci || !held_by_refusal(open, facts));
    Some(Observation {
        ending,
        want,
        blocks,
        checks,
        passed,
        evidence,
        judged,
        // An approval whose commits are merged is carried out, not void.
        void: approval
            .and(want)
            .map(|(_, cause)| cause)
            .filter(|cause| !hands_off && *cause != MoveCause::PartMerged),
        uncounted: given.by.is_some(),
        given,
        record,
        tell_conflict,
        forget: cleared(facts),
        hold_ended,
        back: facts.back,
        part,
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
    /// It gave up its slot for its dependency, or because its worker is dead (#2904), or has one
    /// again (FR-019).
    Slot {
        /// The item.
        item: String,
        /// Whether it holds one now.
        holds: bool,
    },
}

/// Puts `seen` into the item `id`: its ending, its marks, the phase it waits for and what a dead
/// worker means for its slot. The time since
/// when it waits is kept while it waits for the same phase.
pub fn absorb(board: &mut Board, id: &str, seen: &Observation, now: i64) -> Option<Change> {
    let item = board.items.iter_mut().find(|i| i.id == id)?;
    // In IMPLEMENT only a new report that the read made for it accepts, and only checks that passed:
    // right after a push GitHub may have made none yet. The item goes to CI with it.
    let reported = seen.want == Some((Phase::Ci, MoveCause::Reported));
    let checked = matches!(item.phase(), Some(Phase::Ci | Phase::ReviewShip));
    let held = item.open().is_some_and(Open::on_hold);
    // A part that merged passed too (FR-039).
    let green = !seen.part.is_empty()
        || !held && (checked && seen.checks == Checks::Green || reported && seen.passed);
    // Merged: nothing is left to fix, so the count starts anew (#3159).
    let merged = matches!(seen.want, Some((Phase::Handoff, _)));
    if green || merged {
        item.bounces = 0;
    }
    item.judged = seen.judged;
    item.uncounted = seen.uncounted;
    let open = item.open_mut()?;
    if let Some((ending, cause)) = seen.ending {
        let from = open.phase;
        item.state = ItemState::Ended(ending);
        item.dead_since = None;
        return Some(Change::Ended {
            item: id.to_owned(),
            from,
            ending,
            cause,
        });
    }
    open.blocks.clone_from(&seen.blocks);
    if green || merged {
        // `seen` was read before the count was reset.
        open.blocks.remove(&BlockCause::BounceLimit);
    }
    // HANDOFF has no limit, and nothing holds back an item whose work is merged (#3159).
    if let Some((Phase::Handoff, cause)) = seen.want {
        let from = open.phase;
        item.enter(Phase::Handoff, now);
        return Some(Change::Moved {
            item: id.to_owned(),
            from,
            to: Phase::Handoff,
            cause,
        });
    }
    open.want = seen.want.map(|(to, cause)| Want {
        to,
        cause,
        since: open.want.filter(|w| w.to == to).map_or(now, |w| w.since),
    });
    release(item, seen.back, now).then(|| Change::Slot {
        item: id.to_owned(),
        holds: false,
    })
}

/// Keeps since when the worker of `item` is dead, by its marks, and takes the slot from an item
/// whose worker is dead for [`DEAD_SECS`] (#2904 FR-001). `back` says that the worker runs again.
/// Whether the item gave up its slot, or the claim to one that a paused item has.
fn release(item: &mut Item, back: bool, now: i64) -> bool {
    let Some(open) = item.open() else {
        return false;
    };
    let has = |cause: &BlockCause| open.blocks.contains(cause);
    let ended = has(&BlockCause::WorkerFailed) || has(&BlockCause::WorkerStopped);
    let slot = open.slot;
    if !BlockCause::DEAD.iter().any(has) {
        if back {
            item.dead_since = None;
            if let Some(open) = item.open_mut().filter(|o| o.slot == Slot::Released) {
                open.slot = Slot::AfterHold { since: now };
            }
        }
        return false;
    }
    let since = *item.dead_since.get_or_insert(now);
    let gives_up = match slot {
        Slot::Taken | Slot::Paused => now - since >= DEAD_SECS,
        // Nothing starts the session of an item that waits for room, so only a restart from
        // outside can bring this worker back (R3).
        Slot::AfterHold { .. } => ended,
        Slot::OnHold | Slot::Released => false,
    };
    if let Some(open) = item.open_mut().filter(|_| gives_up) {
        open.slot = Slot::Released;
    }
    gives_up && matches!(slot, Slot::Taken | Slot::Paused)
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
/// its own dependents, so this runs until nothing changes. A resumed item that waits only for the
/// item it comes after is paused like the others.
fn take_slots(board: &mut Board, changes: &mut Vec<Change>) {
    let rests = |open: &Open| match open.slot {
        Slot::Taken => true,
        Slot::AfterHold { .. } => {
            open.blocks.is_empty() && !open.want.is_some_and(|w| w.cause.is_return())
        }
        Slot::Paused | Slot::OnHold | Slot::Released => false,
    };
    while let Some(at) = board
        .items
        .iter()
        .position(|i| i.open().is_some_and(rests) && paused(board, i))
    {
        let item = &mut board.items[at];
        let id = item.id.clone();
        let Some(open) = item.open_mut() else {
            return;
        };
        let held = open.holds_slot();
        open.slot = Slot::Paused;
        if held {
            changes.push(Change::Slot {
                item: id,
                holds: false,
            });
        }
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

/// Every item of `board` that `key` says waits, grouped by what it waits for.
fn waiting<K: Ord>(
    board: &Board,
    key: impl Fn(&Item, &Open) -> Option<(K, i64)>,
) -> BTreeMap<K, Vec<Waiting>> {
    let mut groups: BTreeMap<K, Vec<Waiting>> = BTreeMap::new();
    for (at, item) in board.items.iter().enumerate() {
        let Some((group, since)) = item.open().and_then(|open| key(item, open)) else {
            continue;
        };
        groups.entry(group).or_default().push(Waiting {
            at,
            coordinator: item.coordinator.clone(),
            position: item.position,
            since,
        });
    }
    groups
}

/// The pending move of `item` when nothing but room holds it. A return passes a BLOCKED mark and a
/// pause; a forward move does not, so nothing enters REVIEW/SHIP before its dependency is ready.
fn movable(board: &Board, item: &Item, open: &Open) -> Option<Want> {
    open.want
        .filter(|w| w.cause.is_return() || (open.blocks.is_empty() && !paused(board, item)))
}

/// Applies the pending move of `item`. The failed checks that reach the project's limit mark it
/// BLOCKED (FR-035).
fn apply_to(item: &mut Item, limits: &Limits, now: i64) -> Option<Change> {
    let (from, want) = item.open().and_then(|o| Some((o.phase, o.want?)))?;
    let uncounted = item.uncounted;
    // The move does not bring the worker back (#2904 FR-002); in TODO the item has none.
    let dead_since = item.dead_since.filter(|_| want.to != Phase::Todo);
    item.enter(want.to, now);
    item.dead_since = dead_since;
    if want.cause == MoveCause::ChecksFailed && !uncounted {
        item.bounces += 1;
        if item.bounces >= limits.max_ci_bounces {
            if let Some(open) = item.open_mut() {
                open.blocks.insert(BlockCause::BounceLimit);
            }
        }
    }
    Some(Change::Moved {
        item: item.id.clone(),
        from,
        to: want.to,
        cause: want.cause,
    })
}

fn apply(board: &mut Board, at: usize, now: i64, changes: &mut Vec<Change>) {
    let built_in = Limits::default();
    let item = &mut board.items[at];
    let limits = board.limits.get(&item.project).unwrap_or(&built_in);
    changes.extend(apply_to(item, limits, now));
}

/// Takes the slot from the item `at`, whose worker is without a pod: it got no place for it, or its
/// come-back failed for good (#2956 FR-029, #2968 FR-009). From `now` it waits for slot and place together;
/// while it is BLOCKED it asks for nothing.
fn drop_slot(board: &mut Board, at: usize, now: i64, changes: &mut Vec<Change>) {
    let item = &mut board.items[at];
    let id = item.id.clone();
    if let Some(open) = item.open_mut() {
        open.slot = Slot::AfterHold { since: now };
        changes.push(Change::Slot {
            item: id,
            holds: false,
        });
    }
}

/// The first item with a slot whose worker's come-back failed for good.
fn gave_up(board: &Board) -> Option<usize> {
    let rooms = board.rooms.as_ref()?;
    board.items.iter().position(|item| {
        let failed = |o: &Open| o.holds_slot() && o.blocks.contains(&BlockCause::WorkerFailed);
        rooms.gave_up.contains(&item.id) && item.open().is_some_and(failed)
    })
}

/// Carries out the first ask that fits and that no first task holds up (#2956 FR-013, FR-017).
fn admit(board: &mut Board, now: i64, changes: &mut Vec<Change>) -> bool {
    let Some(ask) = room::admit(board) else {
        return false;
    };
    let id = board.items[ask.at].id.clone();
    match ask.step {
        room::Step::Move => apply(board, ask.at, now, changes),
        room::Step::Pod => {}
        room::Step::Slot | room::Step::Elsewhere => {
            if let Some(open) = board.items[ask.at].open_mut() {
                open.slot = Slot::Taken;
            }
            changes.push(Change::Slot {
                item: id.clone(),
                holds: true,
            });
        }
    }
    let host = ask.need.kinds.iter().find_map(|kind| match kind {
        Kind::Host(pools) => Some(pools),
        _ => None,
    });
    if let (Some(pools), Some(rooms)) = (host, &mut board.rooms) {
        rooms.give(&id, pools);
    }
    true
}

/// Extends `path` over `edges` (from, to) until it is closed.
fn close_path(edges: &BTreeMap<(Phase, Phase), usize>, path: &mut Vec<Phase>) -> bool {
    let (Some(&start), Some(&last)) = (path.first(), path.last()) else {
        return false;
    };
    for &(_, to) in edges.keys().filter(|(from, _)| *from == last) {
        if to == start {
            return true;
        }
        if !path.contains(&to) {
            path.push(to);
            if close_path(edges, path) {
                return true;
            }
            path.pop();
        }
    }
    false
}

/// Moves together the slot holders of one project that wait only for each other (FR-009). Every
/// phase keeps its count, so its bound does not matter.
fn exchange(board: &mut Board, now: i64, changes: &mut Vec<Change>) -> bool {
    let waits = waiting(board, |item, open| {
        movable(board, item, open)
            .filter(|_| open.holds_slot())
            .map(|w| ((item.project.clone(), open.phase, w.to), w.since))
    });
    let mut projects: BTreeMap<String, BTreeMap<(Phase, Phase), usize>> = BTreeMap::new();
    for ((project, from, to), group) in waits {
        if let Some(at) = first(group) {
            projects.entry(project).or_default().insert((from, to), at);
        }
    }
    for edges in projects.values() {
        for start in Phase::ALL {
            let mut path = vec![start];
            if close_path(edges, &mut path) {
                let next = path.iter().cycle().skip(1);
                let chain: Vec<usize> = path
                    .iter()
                    .zip(next)
                    .filter_map(|(from, to)| edges.get(&(*from, *to)).copied())
                    .collect();
                for at in chain {
                    apply(board, at, now, changes);
                }
                return true;
            }
        }
    }
    false
}

/// Gives room to the items that wait until none can have it, and says what changed, in order: tasks
/// that run first, returns, items without a slot, forward moves (#2814 FR-008, #2956 FR-013), and
/// when no phase has room the circles (FR-009). A forward move never puts a phase over its limit, a
/// return never over its bound. It ends: each round gives one slot or makes moves, a move clears its
/// want, and nothing in a round gives back what an ask took: a slot that is given up for want of a pod
/// (#2968) is taken again only together with one.
pub fn settle(board: &mut Board, now: i64) -> Vec<Change> {
    let mut changes = Vec::new();
    loop {
        take_slots(board, &mut changes);
        while let Some(at) = gave_up(board) {
            drop_slot(board, at, now, &mut changes);
        }
        if admit(board, now, &mut changes) || exchange(board, now, &mut changes) {
            continue;
        }
        match room::slot_without_pod(board) {
            Some(at) => drop_slot(board, at, now, &mut changes),
            None => return changes,
        }
    }
}

/// What an item that is not BLOCKED waits for, as the board shows it; none when nothing outside
/// its worker holds it.
pub fn wait_cause(board: &Board, item: &Item, checks: Checks) -> Option<WaitCause> {
    let mut cause = held_by(board, item, checks);
    if let Some(WaitCause::Phase {
        phase: Phase::Implement,
        position,
    }) = &mut cause
    {
        let line = room::implement_line(board, &item.project);
        let ahead = line.iter().position(|id| *id == item.id);
        *position = ahead.and_then(|n| u32::try_from(n + 1).ok());
    }
    cause
}

/// [`wait_cause`], without the position.
fn held_by(board: &Board, item: &Item, checks: Checks) -> Option<WaitCause> {
    let open = item.open()?;
    if !open.blocks.is_empty() {
        return None;
    }
    let dependency = || {
        let after = item.after.as_ref().and_then(|a| board.item(a));
        let held = after.and_then(Item::open).is_some_and(Open::on_hold);
        if held {
            WaitCause::OnHoldDependency
        } else {
            WaitCause::Dependency
        }
    };
    if !open.on_hold() {
        let returning = open.want.filter(|w| w.cause.is_return());
        let resumed = matches!(open.slot, Slot::AfterHold { .. });
        if returning.is_none()
            && (paused(board, item) || open.slot == Slot::Paused && !ready(board, item))
        {
            return Some(dependency());
        }
        if (resumed || room::asks_for_pod(board, item)) && room::waits_for_host(board, item) {
            return Some(WaitCause::Machine);
        }
        if open.want.is_some() || !open.holds_slot() {
            let phase = open.want.map_or(open.phase, |w| w.to);
            return Some(WaitCause::Phase {
                phase,
                position: None,
            });
        }
    }
    match open.phase {
        Phase::Todo => item
            .after
            .as_ref()
            .is_some_and(|after| !startable_after(board, after))
            .then(dependency),
        Phase::ReviewShip if !open.on_hold() => None,
        // In IMPLEMENT only an item that returned and is reported again waits for its checks. An
        // item on hold shows what its checks say, wherever it is.
        Phase::Ci | Phase::Implement | Phase::ReviewShip => match checks {
            Checks::Pending => Some(WaitCause::Checks),
            Checks::NoChecks => Some(WaitCause::NoChecks),
            Checks::Failed => Some(WaitCause::ChecksFailed),
            Checks::Unreadable(reason) => Some(WaitCause::GithubUnreadable { reason }),
            Checks::Green | Checks::NotReported => None,
        },
        Phase::Plan | Phase::Handoff => None,
    }
}

/// Whether `item` needs a live worker session (FR-030): in PLAN and IMPLEMENT, unless its work
/// there is done or judged, a user is asked about its failed checks, or its worker is lost.
/// `judged` is what the last [`observe`] said of its report.
pub fn wants_session(item: &Item, judged: Judged) -> bool {
    item.open().is_some_and(|open| {
        // The hand-off brings its worker back itself.
        matches!(open.phase, Phase::Plan | Phase::Implement)
            && open.holds_slot()
            && open.want.is_none()
            && judged != Judged::Unread
            && !stays_stopped(open)
    })
}

/// Whether `item` needs its worker, dead or not (#2904 FR-018): [`wants_session`] as if none of
/// [`BlockCause::DEAD`] was there and, where only room keeps the slot from it, as if it had one.
pub fn needs_worker(item: &Item, judged: Judged) -> bool {
    let mut item = item.clone();
    if let Some(open) = item.open_mut() {
        for cause in BlockCause::DEAD {
            open.blocks.remove(&cause);
        }
        if matches!(open.slot, Slot::Released | Slot::AfterHold { .. }) {
            open.slot = Slot::Taken;
        }
    }
    wants_session(&item, judged)
}

/// Whether an unread answer resumes the parked worker of `item` for one turn (#2899): its item waits
/// for checks, a review or its merge, so it needs no session of its own. One that waits for room, gave
/// its slot up (#2904), is on hold, lost or bounced too often, stays stopped.
pub fn answer_resumes(item: &Item) -> bool {
    item.open().is_some_and(|open| {
        matches!(open.phase, Phase::Ci | Phase::ReviewShip)
            && matches!(open.slot, Slot::Taken | Slot::Paused)
            && open.want.is_none()
            && !stays_stopped(open)
    })
}

/// Whether a mark of the item says that no session of its worker is to be resumed.
fn stays_stopped(open: &Open) -> bool {
    [
        BlockCause::BounceLimit,
        BlockCause::WorkerFailed,
        BlockCause::WorkerStopped,
        BlockCause::WorkspaceLost,
    ]
    .iter()
    .any(|cause| open.blocks.contains(cause))
}

mod handoff;
pub use handoff::{Handoff, IssueAnswer};

mod room;
pub use room::{
    asks_for_pod, comes_after, first_room, host_order, host_room, keepers, kept_pools, lacks,
    lacks_pod_only, obstacle, FirstRoom, FullKind, HostNeed, Kind, Lacks, Obstacle, Outside, Pool,
    PoolRoom, Rooms, Taker,
};

mod decision;
pub use decision::{
    gate, merged_without_approval, DecidedPr, Decision, DecisionKind, Gate, PrResult, Ready,
    ReviewClock, Tries,
};

mod trouble;
pub use crate::platform::client_api::messages::AutoFix;
use trouble::{cleared, trouble_now, untold_conflicts};
pub use trouble::{
    Given, GoAhead, HoldEnd, HoldState, PrTrouble, ToldConflict, Trouble, TroubleHold,
    TroubleRecord,
};

#[cfg(test)]
mod approval;
#[cfg(test)]
mod dead;
#[cfg(test)]
mod holds;
#[cfg(test)]
mod refused;
#[cfg(test)]
mod returns;
#[cfg(test)]
mod tests;
