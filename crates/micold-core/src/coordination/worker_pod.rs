//! One worker's pod as the orchestrator stores it (#2915, data-model.md `worker_pods`), and
//! [`step`], the pure transition of its start, close and release (plan *Design* 3 and 5). It is
//! fed with what the orchestrator observed and answers what to write and what to do. No I/O here.
//!
//! Every effect is asked for again on each tick until what it aims at is observed, so that a
//! driver that was cut off between the write and the effect goes on where it was.

use super::coordinator::WorkerSession;
use super::coordinator_pod::{text_enum, TemplateSeen};
use super::last_size::{self, LastSize};
use super::worker_place::{self, PodAt};
use super::worker_resize::{self, HeldSeen, HoldSeen, Resize, SizesSeen};

/// How far a worker's pod got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerState {
    /// The start was accepted and its session does not run yet.
    Starting,
    /// Its session runs, or ran and its unit is not over.
    Running,
    /// Its session ran, its unit is not over, and its daemon is away longer than the bound.
    Unreachable,
    /// Its unit is over: the session is ended and its work checked.
    Checking,
    /// Something in it is unsaved, or could not be read.
    Kept,
    /// Its instance, volume, secrets and registration are being removed.
    Releasing,
}

/// What a start waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartStep {
    /// Its daemon is online.
    Pod,
    /// Every repository of the project is there.
    Clone,
    /// Its worktree is made.
    Workspace,
    /// Its session runs.
    Session,
}

/// Why a worker's unit is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    /// It was closed.
    Closed,
    /// Its worktree was deleted.
    Deleted,
    /// Its coordinator was removed.
    Removed,
}

/// Why a start waits, failed or ended, or what became of a worker that ran (contracts/agent-tools.md, *Cause keys*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerCause {
    /// Its daemon was not online within the bound after it was placed.
    NotOnline,
    /// Its pod or a step in it failed for a reason with no key of its own.
    Failed,
    /// Its image could not be pulled.
    Image,
    /// Its volume could not be made or bound.
    Storage,
    /// The clone broke off.
    CloneBrokenOff,
    /// The clone did not end within the bound.
    CloneTimeout,
    /// The repository refused the clone: ends the start at once.
    CloneRefused,
    /// The repository has no commit: ends the start at once.
    RepositoryEmpty,
    /// The template is missing or makes no workers: ends the start at once.
    NoTemplate,
    /// The template keeps volumes: ends the start at once.
    RetentionKeep,
    /// A coordinator that needs a pod goes first: a wait.
    NoPlace,
    /// No node can take the pod: a wait.
    NoNode,
    /// The namespace's quota is used up: a wait.
    Quota,
    /// The listener is not running: a wait.
    ListenerNotRunning,
    /// Its session ran and its daemon is away: its pod and volume stay.
    Unreachable,
    /// Its session ran and its next pod, which asks for more than the last one, finds no room (#2996
    /// FR-030).
    WaitingForRoom,
    /// Its session ran and its volume is gone, with all that was not pushed.
    Lost,
    /// Its daemon was revoked, so its next pod is not let in (#2968).
    Revoked,
    /// Its new pod is up and its session could not be started in it (#3080).
    NotResumed,
}

text_enum!(WorkerState {
    Starting => "starting",
    Running => "running",
    Unreachable => "unreachable",
    Checking => "checking",
    Kept => "kept",
    Releasing => "releasing",
});
text_enum!(StartStep {
    Pod => "pod",
    Clone => "clone",
    Workspace => "workspace",
    Session => "session",
});
text_enum!(Over { Closed => "closed", Deleted => "deleted", Removed => "removed" });
text_enum!(WorkerCause {
    NotOnline => "worker.pod.not_online",
    Failed => "worker.pod.failed",
    Image => "worker.pod.image",
    Storage => "worker.pod.storage",
    CloneBrokenOff => "worker.pod.clone_broken_off",
    CloneTimeout => "worker.pod.clone_timeout",
    CloneRefused => "worker.pod.clone_refused",
    RepositoryEmpty => "worker.pod.repository_empty",
    NoTemplate => "worker.pod.no_template",
    RetentionKeep => "worker.pod.retention_keep",
    NoPlace => "worker.pod.no_place",
    NoNode => "worker.pod.no_node",
    Quota => "worker.pod.quota",
    ListenerNotRunning => "worker.pod.listener_not_running",
    Unreachable => "worker.pod.unreachable",
    WaitingForRoom => "worker.pod.waiting_for_room",
    NotResumed => "worker.pod.not_resumed",
    Lost => "worker.pod.lost",
    Revoked => "worker.pod.revoked",
});

impl WorkerCause {
    /// The i18n key.
    pub fn key(self) -> &'static str {
        self.as_str()
    }

    /// Whether it only delays a start.
    #[must_use]
    pub fn is_wait(self) -> bool {
        matches!(
            self,
            Self::NoPlace | Self::NoNode | Self::Quota | Self::ListenerNotRunning
        )
    }
}

/// What an accepted start knows about its worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accepted {
    /// The id its unit will have.
    pub unit: String,
    /// The coordinator that started it.
    pub coordinator: String,
    /// The project's id.
    pub project: String,
    /// The branch of its worktree.
    pub branch: String,
    /// The name of its worktree.
    pub worktree: String,
    /// The queue task; `None` for a direct `create_worktree`.
    pub task: Option<String>,
    /// One per start: the key of its one message.
    pub start_id: String,
    /// Whether its session gets a first prompt.
    pub has_prompt: bool,
    /// How its session starts (#2811).
    pub session: WorkerSession,
}

/// One row of `worker_pods`. Not serializable: `instance` names a daemon, which no agent-facing
/// form may carry (#2778 FR-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerRecord {
    /// The id its unit has or will have.
    pub unit: String,
    /// The coordinator that started it.
    pub coordinator: String,
    /// The project's id.
    pub project: String,
    /// The branch of its worktree.
    pub branch: String,
    /// The name of its worktree.
    pub worktree: String,
    /// The queue task; `None` for a direct `create_worktree`.
    pub task: Option<String>,
    /// One per start: the key of its one message.
    pub start_id: String,
    /// How far it got.
    pub state: WorkerState,
    /// While `starting`: what it waits for. `None` between two attempts, while the instance of
    /// the last one, if it is still named, is removed.
    pub step: Option<StartStep>,
    /// The provisioned daemon's row id of the current attempt.
    pub instance: Option<String>,
    /// Failed attempts of this start.
    pub attempts: u32,
    /// The last cause ([`WorkerCause::key`]).
    pub cause: Option<String>,
    /// The cause in plain words; never a secret and never a daemon's name.
    pub cause_detail: Option<String>,
    /// When the current attempt's daemon came online, or came back, Unix seconds.
    pub online_at: Option<i64>,
    /// Whether the first prompt was sent, or there is none.
    pub briefed: bool,
    /// When its session first ran.
    pub running_since: Option<i64>,
    /// Whether the cluster gave the pod of the current attempt its node, linked or not: such a pod
    /// frees a node when it goes (#2956 FR-016).
    pub on_node: bool,
    /// When its daemon's link was first seen down.
    pub unlinked_since: Option<i64>,
    /// Why its unit is over; `None` while it is not.
    pub over: Option<Over>,
    /// When its unit was over.
    pub over_at: Option<i64>,
    /// The user who confirmed the loss of what is in it.
    pub confirmed_by: Option<String>,
    /// JSON of the unsaved work that was read last; `None` when there was none, or no check yet.
    pub unsaved: Option<String>,
    /// When it was read.
    pub checked_at: Option<i64>,
    /// How its session starts, resolved when the start was accepted (#2811).
    pub session: WorkerSession,
    /// How far its change to a pod of another size is (#2996).
    pub resize: Resize,
    /// The memory that the next pod asks for, while [`Self::resize`] is under way: a quantity.
    pub resize_memory: Option<String>,
    /// Its processor.
    pub resize_cpu: Option<String>,
    /// The last size of a worker that waits or waited for room, and the choice to go on at it
    /// (#3079).
    pub last_size: Option<LastSize>,
    /// Where its pod is (#2968). While it is not [`PodAt::Present`], `attempts` and `step` are
    /// those of its come-back.
    pub pod: PodAt,
    /// Since when it has had no pod.
    pub away_since: Option<i64>,
    /// When a turn was last seen in it, or it was brought back.
    pub active_at: Option<i64>,
    /// Since when somebody wants its pod and it has not come back.
    pub wanted_since: Option<i64>,
    /// Whether a user's **Start session** brings or brought its pod back.
    pub by_hand: bool,
    /// The labels of the repositories that it was given; `None` when that is not known.
    pub received: Option<Vec<String>>,
    /// When the start was accepted.
    pub created_at: i64,
    /// When the row last changed.
    pub updated_at: i64,
}

/// An end that a request writes into the row (plan *Design* 3, *Cancel*, 5 and 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// `cancel_task` or `close_unit`.
    Closed,
    /// `delete_worktree`.
    Deleted,
    /// The coordinator's removal, with the user who confirmed it.
    Removed {
        /// The user's name.
        by: String,
    },
    /// A user discards what is in the pod.
    Discarded {
        /// The user's name.
        by: String,
    },
}

impl WorkerRecord {
    /// The row of a start that was just accepted.
    pub fn accepted(start: Accepted, now: i64) -> Self {
        Self {
            unit: start.unit,
            coordinator: start.coordinator,
            project: start.project,
            branch: start.branch,
            worktree: start.worktree,
            task: start.task,
            start_id: start.start_id,
            state: WorkerState::Starting,
            step: Some(StartStep::Pod),
            instance: None,
            attempts: 0,
            cause: None,
            cause_detail: None,
            online_at: None,
            briefed: !start.has_prompt,
            running_since: None,
            on_node: false,
            unlinked_since: None,
            over: None,
            over_at: None,
            confirmed_by: None,
            unsaved: None,
            checked_at: None,
            session: start.session,
            resize: Resize::None,
            resize_memory: None,
            resize_cpu: None,
            last_size: None,
            pod: PodAt::Present,
            away_since: None,
            active_at: None,
            wanted_since: None,
            by_hand: false,
            received: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// The row after `end`; `None` when it is being released already, which nothing changes. A
    /// starting worker has nothing to lose and is released at once, as is a confirmed loss. A
    /// worker that is discarded before its unit is over is lost.
    #[must_use]
    pub fn ended(&self, end: Ended, now: i64) -> Option<Self> {
        if self.state == WorkerState::Releasing {
            return None;
        }
        let (over, confirmed_by) = match end {
            Ended::Closed => (Some(Over::Closed), None),
            Ended::Deleted => (Some(Over::Deleted), None),
            Ended::Removed { by } => (Some(Over::Removed), Some(by)),
            Ended::Discarded { by } => (self.over, Some(by)),
        };
        let state = match self.state {
            _ if confirmed_by.is_some() => WorkerState::Releasing,
            WorkerState::Starting => WorkerState::Releasing,
            WorkerState::Kept => WorkerState::Kept,
            _ => WorkerState::Checking,
        };
        let row = match (self.state, over) {
            (WorkerState::Unreachable, None) => self.with_cause(WorkerCause::Lost, None),
            (WorkerState::Unreachable, Some(_)) => self.reached(),
            _ => self.clone(),
        };
        Some(Self {
            state,
            step: None,
            over,
            over_at: self.over_at.or(over.map(|_| now)),
            confirmed_by,
            // One that is released does not come back any more.
            wanted_since: row.wanted_since.filter(|_| state != WorkerState::Releasing),
            updated_at: now,
            ..row
        })
    }

    /// Whether its work was lost before its unit was over: the unit is stopped for it (FR-024).
    pub fn is_lost(&self) -> bool {
        self.state == WorkerState::Releasing
            && self.over.is_none()
            && self.cause.as_deref() == Some(WorkerCause::Lost.key())
    }

    /// Whether the worker's end is judged by its pod alone, not by what its session does: its
    /// daemon is away, or its pod is on its way out or was given back.
    pub fn is_away(&self) -> bool {
        matches!(
            self.state,
            WorkerState::Unreachable | WorkerState::Releasing
        ) || self.state == WorkerState::Running && self.unlinked_since.is_some()
            || self.is_without_pod()
    }

    /// Whether its next pod asks for more and finds no room (#2996 FR-030): it is not unreachable.
    pub fn waits_for_room(&self) -> bool {
        self.state == WorkerState::Unreachable && self.resize == Resize::WaitingForRoom
    }

    pub(super) fn with_cause(&self, cause: WorkerCause, detail: Option<String>) -> Self {
        Self {
            cause: Some(cause.key().to_owned()),
            cause_detail: detail,
            ..self.clone()
        }
    }

    /// The same row without its daemon's absence.
    pub(super) fn reached(&self) -> Self {
        let told = self.state == WorkerState::Unreachable;
        Self {
            unlinked_since: None,
            cause: self.cause.clone().filter(|_| !told),
            cause_detail: self.cause_detail.clone().filter(|_| !told),
            ..self.clone()
        }
    }

    /// The same row without the cause of a wait that is over.
    pub(super) fn placed(&self) -> Self {
        let waited = self
            .cause
            .as_deref()
            .and_then(WorkerCause::parse)
            .is_some_and(WorkerCause::is_wait);
        if waited {
            Self {
                cause: None,
                cause_detail: None,
                ..self.clone()
            }
        } else {
            self.clone()
        }
    }
}

/// How the start of an instance ended without a daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The listener is not running: the instance is resumed, nothing counted.
    ListenerNotRunning,
    /// The orchestrator restarted during the start: resumed, nothing counted.
    Interrupted,
    /// The cluster had no room for it within the bound, with its own reason.
    NoRoom(WorkerCause, Option<String>),
    /// A failed attempt.
    Counted(WorkerCause, Option<String>),
    /// A failed attempt too: its daemon runs in a version that is not supported. It is stopped before
    /// it is started again.
    Unsupported(Option<String>),
}

/// The instance the row names, as its provisioned row says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceSeen {
    /// Its start is under way.
    Starting,
    /// The cluster gave it a node, or did not look for one yet; its daemon has not enrolled.
    Placed,
    /// It waits for room in the cluster.
    Waiting(WorkerCause, Option<String>),
    /// Its daemon enrolled.
    Running,
    /// Its start failed.
    Failed(Failure),
    /// It is not there, nor anything of it; for a worker that ran, also one whose volume is gone.
    Absent,
}

/// The project's repositories on the worker's daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloneSeen {
    /// At least one was not asked for.
    Absent,
    /// All were asked for.
    UnderWay,
    /// All are there.
    Listed,
    /// The host refused one, in plain words.
    Refused(String),
    /// One has no commit.
    Empty(String),
    /// One broke off.
    BrokenOff(String),
}

/// How far making the worktree and its session got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartSeen {
    /// The worktree is there, its session is not.
    WorktreeMade,
    /// The daemon lists the session.
    Runs,
    /// It failed, in plain words.
    Failed(String),
}

/// The worker's session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionSeen {
    /// A turn runs.
    InTurn,
    /// It is there and waits.
    Idle,
    /// It is not there.
    Ended,
}

/// The answer to [`Effect::Check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsavedSeen {
    /// All was read and nothing is unsaved.
    Nothing,
    /// JSON of what is unsaved.
    Left(String),
    /// JSON of why it could not be read.
    Unknown(String),
}

/// What the task of a worker whose unit is not over asks of it (#2968, data-model.md *State table*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskSeen {
    /// The board wants its session.
    Wants,
    /// It is on hold.
    OnHold,
    /// Its worker is parked, and the board does not want it: it waits for a slot, its checks, a
    /// review, an approval or its merge.
    Parked,
    /// It is Done, and its worker has the hand-off to do (#3060): no slot of the board brings that back.
    HandsOff,
    /// Its worker works, waits for an answer, failed or was stopped, or has no task.
    Other,
}

/// What the orchestrator observed of one worker, for one [`step`]. `None` is "could not be told",
/// on which nothing is decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// Unix seconds now.
    pub now: i64,
    /// The id of an instance that would be made now.
    pub next_instance: String,
    /// The template, read only while an instance is to be made.
    pub template: TemplateSeen,
    /// Whether a coordinator that needs a pod goes first (places.rs).
    pub hold: bool,
    /// The instance the row names.
    pub instance: Option<InstanceSeen>,
    /// Whether the registration of an absent instance is revoked.
    pub revoked: bool,
    /// Whether the worker's daemon is linked now.
    pub linked: Option<bool>,
    /// Whether this process looks at it for the first time: every daemon links anew then.
    pub first_look: bool,
    /// Whether its coordinator is being removed or was.
    pub coordinator_removed: bool,
    /// While `clone`.
    pub clone: Option<CloneSeen>,
    /// While `workspace` or `session`.
    pub start: Option<StartSeen>,
    /// The first prompt was handed over just now.
    pub prompt_sent: bool,
    /// Whether the unit was closed.
    pub unit_closed: bool,
    /// Whether a person started its session after its task was finished, and did not end it (#3060).
    pub by_person: bool,
    /// The worker's session.
    pub session: Option<SessionSeen>,
    /// What its task asks of it, while its unit is not over.
    pub task: Option<TaskSeen>,
    /// Whether its unit is parked or ended, so that no session is due to come back.
    pub at_rest: bool,
    /// A turn ended since the last look.
    pub turn_ended: bool,
    /// What a check that began after `session` was observed read.
    pub unsaved: Option<UnsavedSeen>,
    /// The sizes of its pods, as the cluster says; read only when they decide something (#2996).
    pub sizes: Option<SizesSeen>,
    /// Its daemon keeps its sessions from working.
    pub held: Option<HeldSeen>,
    /// The limit, in MiB, under which it was killed for want of memory, when that is its last
    /// failure.
    pub killed_mib: Option<u64>,
    /// When that kill was, in Unix seconds.
    pub killed_at: Option<i64>,
    /// The answer to [`Effect::Hold`], just now.
    pub hold_answer: Option<HoldSeen>,
    /// The labels of the project's repositories, with [`CloneSeen::Listed`].
    pub received: Option<Vec<String>>,
    /// While its pod is given back: whether none of it is left, for certain (#2968).
    pub away: Option<bool>,
    /// Why [`Effect::ResumeSession`] did not start the session, just now.
    pub resume_failed: Option<String>,
}

impl Seen {
    /// Nothing but the time and the id for a next instance.
    pub fn nothing(now: i64, next_instance: &str) -> Self {
        Self {
            now,
            next_instance: next_instance.to_owned(),
            template: TemplateSeen::NotRead,
            hold: false,
            instance: None,
            revoked: false,
            linked: None,
            first_look: false,
            coordinator_removed: false,
            clone: None,
            start: None,
            prompt_sent: false,
            unit_closed: false,
            by_person: false,
            session: None,
            task: None,
            at_rest: false,
            turn_ended: false,
            unsaved: None,
            sizes: None,
            held: None,
            killed_mib: None,
            killed_at: None,
            hold_answer: None,
            received: None,
            away: None,
            resume_failed: None,
        }
    }

    /// Whether the session of a daemon that is linked again goes on, or none was due.
    pub(super) fn resumed(&self) -> bool {
        self.at_rest || self.session != Some(SessionSeen::Ended)
    }
}

/// How a start ended without a worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoWorker {
    /// Its last attempt failed, or a cause that another attempt does not cure.
    Failed,
    /// There was no room; `quiet` when it was the cluster's, which starts a quiet time.
    NoRoom {
        /// Whether a quiet time begins.
        quiet: bool,
    },
    /// It was cancelled.
    Cancelled,
}

/// What belongs into the transaction that writes the row, beside the row (plan *Design* 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The unit row, the task's link and `worker_started`.
    Started,
    /// The item back to TODO or cancelled, and the message of the start.
    NoWorker(NoWorker),
    /// `worker_kept`.
    Kept,
    /// The item's mark and `worker_unreachable`.
    Unreachable,
    /// The item's mark and `worker_waiting_for_room` (#2996 FR-030).
    WaitingForRoom,
    /// The mark away again and `worker_back`.
    Back {
        /// Whether its session is there again, or needs none now.
        resumed: bool,
    },
    /// The unit `stopped`, the item's mark and `worker_lost`.
    Lost,
    /// The row itself is deleted: nothing of the pod is left.
    Released,
    /// The cluster had no room for a pod that comes back: a quiet time begins (#2968).
    NoRoomToComeBack,
    /// The pod of a worker that was told unreachable is given back: the mark goes, and the coordinator
    /// is told so (#2968 FR-004).
    PutAway,
    /// The last attempt of a come-back failed and its unit is not over: the unit failed (#2968 FR-009).
    ComeBackFailed,
}

/// What the driver does after the write. Each is safe to do again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Make the instance under this id and start it.
    MakeInstance(String),
    /// Start the same instance again.
    ResumeInstance(String),
    /// Revoke the session's credentials and delete the instance with all that belongs to it.
    Remove(String),
    /// Revoke the registration of the daemon of an instance that is gone, and drop its projects.
    Revoke(String),
    /// Ask the daemon for each repository that it does not have.
    Clone,
    /// Make the worktree and the session, or take over what is there.
    StartSession,
    /// Send the first prompt.
    SendPrompt,
    /// End the session.
    EndSession,
    /// Start the session again in its conversation: its new pod did not (#3080).
    ResumeSession,
    /// Read what is unsaved.
    Check,
    /// Ask its daemon to run no turn and to begin none (#2996).
    Hold,
    /// Tell its daemon that its sessions may work.
    Resume,
    /// Suspend the instance: its pod ends, its volume stays.
    Suspend,
    /// Take the suspension back: its next pod has the values in force.
    Unsuspend,
    /// Have its next pod keep the last size (#3079).
    KeepLastSize,
    /// Take that back: its next pod has the values in force.
    DropLastSize,
    /// Stop the instance: its pod goes, its volume stays, and nothing starts it by itself (#2968).
    GiveBack,
    /// Take a place for its pod, when there is one that nobody else goes first for.
    TakePlace,
    /// Start the same instance again on its volume.
    BringBack,
    /// Run its session again in its conversation.
    RestartSession,
}

/// The bounds of a worker's pod, in seconds. How long an instance may wait for room or take to
/// come online is the provisioner's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// Failed attempts that end a start (FR-009).
    pub max_attempts: u32,
    /// How long a clone may take from `online_at`.
    pub clone: i64,
    /// How long the turn of a closed worker may go on (FR-017).
    pub last_turn: i64,
    /// How often a kept pod is checked (FR-019).
    pub recheck: i64,
    /// How long a daemon may be away before its worker counts as unreachable (FR-034). There is no
    /// bound after which it is lost: its volume may hold the only copy of the work.
    pub relink: i64,
    /// How long the session of a daemon that is back may take to come back too.
    pub resume: i64,
    /// How long work that cannot be read is asked for again (#2968 FR-002).
    pub unread: i64,
    /// How long a pod stays that a user brought back and in which no turn runs (#2968 FR-010).
    pub idle: i64,
}

/// Failed attempts that end a start or a come-back.
pub(super) const MAX_ATTEMPTS: u32 = 3;

impl Default for Bounds {
    fn default() -> Self {
        Self {
            max_attempts: MAX_ATTEMPTS,
            clone: 600,
            last_turn: 600,
            recheck: 30,
            relink: 180,
            resume: 60,
            unread: 60,
            idle: 600,
        }
    }
}

/// The answer of [`step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stepped {
    /// The row to store; the same one when nothing changed.
    pub record: WorkerRecord,
    /// What is written with it.
    pub change: Option<Change>,
    /// What is done after the write.
    pub effects: Vec<Effect>,
}

impl Stepped {
    pub(super) fn new(record: WorkerRecord, effects: Vec<Effect>) -> Self {
        Self {
            record,
            change: None,
            effects,
        }
    }

    pub(super) fn stay(record: &WorkerRecord) -> Self {
        Self::new(record.clone(), Vec::new())
    }

    pub(super) fn ask(record: &WorkerRecord, effect: Effect) -> Self {
        Self::new(record.clone(), vec![effect])
    }
}

/// The transition of one worker's pod for what was `seen` of it.
pub fn step(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    let is_due_nowhere = matches!(record.state, WorkerState::Starting | WorkerState::Releasing);
    let mut stepped = match record.state {
        _ if record.pod != PodAt::Present && !is_due_nowhere => {
            worker_place::step(record, seen, bounds)
        }
        WorkerState::Starting => starting(record, seen, bounds),
        WorkerState::Running | WorkerState::Unreachable => running(record, seen, bounds),
        WorkerState::Checking => {
            worker_resize::over(record, seen).unwrap_or_else(|| checking(record, seen, bounds))
        }
        // It is given back in the middle of a resize too: its next pod has the size in force then.
        WorkerState::Kept => worker_place::kept(record, seen, bounds),
        WorkerState::Releasing => releasing(record, seen),
    };
    if matches!(
        record.state,
        WorkerState::Starting | WorkerState::Checking | WorkerState::Kept
    ) || record.pod == PodAt::Resuming
    {
        stepped = worker_resize::released(stepped, record, seen);
    }
    last_size::settle(&mut stepped, seen);
    if stepped.record != *record {
        stepped.record.updated_at = seen.now;
    }
    stepped
}

fn starting(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    if seen.coordinator_removed {
        let record = WorkerRecord {
            over: Some(Over::Removed),
            over_at: Some(seen.now),
            ..record.clone()
        };
        return without_worker(record, NoWorker::Cancelled);
    }
    let Some(current) = record.step else {
        return between_attempts(record, seen);
    };
    let Some(instance) = &record.instance else {
        return next_attempt(record, seen);
    };
    if current == StartStep::Pod {
        return pod(record, instance, seen, bounds);
    }
    match &seen.instance {
        Some(InstanceSeen::Absent) => {
            return failed_attempt(record, WorkerCause::Failed, None, bounds)
        }
        Some(InstanceSeen::Failed(Failure::Counted(cause, detail))) => {
            return failed_attempt(record, *cause, detail.clone(), bounds)
        }
        Some(InstanceSeen::Failed(Failure::Unsupported(detail))) => {
            return failed_attempt(record, WorkerCause::Failed, detail.clone(), bounds)
        }
        _ => {}
    }
    if current == StartStep::Clone {
        clone(record, seen, bounds)
    } else {
        session(record, seen, bounds)
    }
}

/// The instance of the last attempt is seen gone before the next one is made.
fn between_attempts(record: &WorkerRecord, seen: &Seen) -> Stepped {
    match removal(record, seen) {
        Removal::Wait => Stepped::stay(record),
        Removal::Ask(effect) => Stepped::ask(record, effect),
        Removal::Gone => next_attempt(
            &WorkerRecord {
                instance: None,
                on_node: false,
                ..record.clone()
            },
            seen,
        ),
    }
}

fn next_attempt(record: &WorkerRecord, seen: &Seen) -> Stepped {
    if seen.hold && record.attempts > 0 {
        return without_worker(
            record.with_cause(WorkerCause::NoPlace, None),
            NoWorker::NoRoom { quiet: false },
        );
    }
    let useless = |cause| without_worker(record.with_cause(cause, None), NoWorker::Failed);
    match seen.template {
        TemplateSeen::NotRead => Stepped::stay(record),
        TemplateSeen::Missing => useless(WorkerCause::NoTemplate),
        TemplateSeen::Keep => useless(WorkerCause::RetentionKeep),
        TemplateSeen::Ready => Stepped::new(
            WorkerRecord {
                step: Some(StartStep::Pod),
                instance: Some(seen.next_instance.clone()),
                online_at: None,
                ..record.clone()
            },
            vec![Effect::MakeInstance(seen.next_instance.clone())],
        ),
    }
}

fn pod(record: &WorkerRecord, instance: &str, seen: &Seen, bounds: &Bounds) -> Stepped {
    let resume = |record| Stepped::new(record, vec![Effect::ResumeInstance(instance.to_owned())]);
    match &seen.instance {
        None => Stepped::stay(record),
        Some(InstanceSeen::Absent) => {
            Stepped::ask(record, Effect::MakeInstance(instance.to_owned()))
        }
        Some(InstanceSeen::Starting) => Stepped::stay(&record.placed()),
        Some(InstanceSeen::Placed) => Stepped::stay(&WorkerRecord {
            on_node: true,
            ..record.placed()
        }),
        Some(InstanceSeen::Waiting(cause, detail)) => Stepped::stay(&WorkerRecord {
            on_node: false,
            ..record.with_cause(*cause, detail.clone())
        }),
        Some(InstanceSeen::Running) if seen.linked == Some(true) => Stepped::new(
            WorkerRecord {
                step: Some(StartStep::Clone),
                online_at: Some(seen.now),
                on_node: true,
                ..record.placed()
            },
            vec![Effect::Clone],
        ),
        Some(InstanceSeen::Running) => Stepped::stay(&WorkerRecord {
            on_node: true,
            ..record.clone()
        }),
        Some(InstanceSeen::Failed(failure)) => match failure {
            Failure::ListenerNotRunning => {
                resume(record.with_cause(WorkerCause::ListenerNotRunning, None))
            }
            Failure::Interrupted => resume(record.clone()),
            Failure::NoRoom(cause, detail) => without_worker(
                WorkerRecord {
                    on_node: false,
                    ..record.with_cause(*cause, detail.clone())
                },
                NoWorker::NoRoom { quiet: true },
            ),
            Failure::Counted(cause, detail) => {
                failed_attempt(record, *cause, detail.clone(), bounds)
            }
            Failure::Unsupported(detail) => {
                failed_attempt(record, WorkerCause::Failed, detail.clone(), bounds)
            }
        },
    }
}

fn clone(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    let useless = |cause, detail: &String| {
        without_worker(
            record.with_cause(cause, Some(detail.clone())),
            NoWorker::Failed,
        )
    };
    match &seen.clone {
        Some(CloneSeen::Listed) => {
            return Stepped::new(
                WorkerRecord {
                    step: Some(StartStep::Workspace),
                    received: seen.received.clone(),
                    ..record.clone()
                },
                vec![Effect::StartSession],
            )
        }
        Some(CloneSeen::Refused(detail)) => return useless(WorkerCause::CloneRefused, detail),
        Some(CloneSeen::Empty(detail)) => return useless(WorkerCause::RepositoryEmpty, detail),
        Some(CloneSeen::BrokenOff(detail)) => {
            return failed_attempt(
                record,
                WorkerCause::CloneBrokenOff,
                Some(detail.clone()),
                bounds,
            )
        }
        Some(CloneSeen::Absent | CloneSeen::UnderWay) | None => {}
    }
    let since = record.online_at.unwrap_or(record.updated_at);
    if seen.now.saturating_sub(since) >= bounds.clone {
        return failed_attempt(record, WorkerCause::CloneTimeout, None, bounds);
    }
    if seen.clone == Some(CloneSeen::Absent) {
        Stepped::ask(record, Effect::Clone)
    } else {
        Stepped::stay(record)
    }
}

fn session(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    match &seen.start {
        None => Stepped::ask(record, Effect::StartSession),
        Some(StartSeen::WorktreeMade) => Stepped::new(
            WorkerRecord {
                step: Some(StartStep::Session),
                ..record.clone()
            },
            vec![Effect::StartSession],
        ),
        Some(StartSeen::Failed(detail)) => {
            failed_attempt(record, WorkerCause::Failed, Some(detail.clone()), bounds)
        }
        Some(StartSeen::Runs) => {
            let running = WorkerRecord {
                state: WorkerState::Running,
                step: None,
                cause: None,
                cause_detail: None,
                running_since: Some(seen.now),
                ..record.clone()
            };
            let effects = if running.briefed {
                Vec::new()
            } else {
                vec![Effect::SendPrompt]
            };
            Stepped {
                record: running,
                change: Some(Change::Started),
                effects,
            }
        }
    }
}

fn failed_attempt(
    record: &WorkerRecord,
    cause: WorkerCause,
    detail: Option<String>,
    bounds: &Bounds,
) -> Stepped {
    let failed = WorkerRecord {
        step: None,
        attempts: record.attempts.saturating_add(1),
        online_at: None,
        ..record.with_cause(cause, detail)
    };
    if failed.attempts >= bounds.max_attempts {
        return without_worker(failed, NoWorker::Failed);
    }
    let effects = remove(&failed);
    Stepped::new(failed, effects)
}

/// The start ends here: nothing in its pod is anybody's work, so it is released unchecked.
fn without_worker(record: WorkerRecord, end: NoWorker) -> Stepped {
    let record = WorkerRecord {
        state: WorkerState::Releasing,
        step: None,
        ..record
    };
    let effects = remove(&record);
    Stepped {
        record,
        change: Some(Change::NoWorker(end)),
        effects,
    }
}

fn remove(record: &WorkerRecord) -> Vec<Effect> {
    record
        .instance
        .clone()
        .map(Effect::Remove)
        .into_iter()
        .collect()
}

fn running(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    if seen.unit_closed {
        return Stepped::stay(&WorkerRecord {
            state: WorkerState::Checking,
            over: Some(Over::Closed),
            over_at: Some(seen.now),
            ..record.reached()
        });
    }
    if seen.instance == Some(InstanceSeen::Absent) {
        return Stepped {
            change: Some(Change::Lost),
            ..lost(record)
        };
    }
    // One that is given back drops its resize: its next pod has the size in force then.
    if let Some(stepped) = worker_place::without_work(record, seen, bounds) {
        return stepped;
    }
    if let Some(stepped) = worker_resize::running(record, seen, bounds) {
        return stepped;
    }
    match seen.linked {
        None => return Stepped::stay(record),
        Some(false) => return unlinked(record, seen, bounds),
        Some(true) if record.unlinked_since.is_some() => return relinked(record, seen, bounds),
        Some(true) => {}
    }
    // It was started after all: what was said of that is over.
    let not_resumed = record.cause.as_deref() == Some(WorkerCause::NotResumed.key());
    if not_resumed && matches!(seen.session, Some(SessionSeen::InTurn | SessionSeen::Idle)) {
        return Stepped::stay(&WorkerRecord {
            cause: None,
            cause_detail: None,
            ..record.clone()
        });
    }
    if record.briefed {
        Stepped::stay(record)
    } else if seen.prompt_sent {
        Stepped::stay(&WorkerRecord {
            briefed: true,
            ..record.clone()
        })
    } else {
        Stepped::ask(record, Effect::SendPrompt)
    }
}

/// Its volume is gone: there is nothing to check.
pub(super) fn lost(record: &WorkerRecord) -> Stepped {
    let record = WorkerRecord {
        state: WorkerState::Releasing,
        ..record.with_cause(WorkerCause::Lost, None)
    };
    let effects = remove(&record);
    Stepped::new(record, effects)
}

/// Its daemon is away: a restart until the bound is over, unreachable after it, and never lost.
pub(super) fn unlinked(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    let starts_over = seen.first_look && record.state == WorkerState::Running;
    let since = record
        .unlinked_since
        .filter(|_| !starts_over)
        .unwrap_or(seen.now);
    let away = WorkerRecord {
        unlinked_since: Some(since),
        online_at: None,
        ..record.clone()
    };
    unreachable_after(away, since, seen, bounds)
}

/// Its daemon is linked again. The worker is back when its session is, or when none is due.
pub(super) fn relinked(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    let online = record.online_at.unwrap_or(seen.now);
    let is_back = match seen.session {
        Some(SessionSeen::InTurn | SessionSeen::Idle) => true,
        Some(SessionSeen::Ended) => {
            seen.at_rest || seen.now.saturating_sub(online) >= bounds.resume
        }
        None => false,
    };
    let linked = WorkerRecord {
        online_at: Some(online),
        ..record.clone()
    };
    if !is_back {
        return unreachable_after(linked, online, seen, bounds);
    }
    let resumed = seen.resumed();
    Stepped {
        change: (record.state == WorkerState::Unreachable).then_some(Change::Back { resumed }),
        ..Stepped::stay(&WorkerRecord {
            state: WorkerState::Running,
            ..linked.reached()
        })
    }
}

fn unreachable_after(record: WorkerRecord, since: i64, seen: &Seen, bounds: &Bounds) -> Stepped {
    if record.state == WorkerState::Unreachable || seen.now.saturating_sub(since) < bounds.relink {
        return Stepped::new(record, Vec::new());
    }
    Stepped {
        change: Some(Change::Unreachable),
        ..Stepped::stay(&WorkerRecord {
            state: WorkerState::Unreachable,
            ..record.with_cause(WorkerCause::Unreachable, None)
        })
    }
}

fn checking(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    if seen.instance == Some(InstanceSeen::Absent) {
        return lost(record);
    }
    let Some(linked) = seen.linked else {
        return Stepped::stay(record);
    };
    // Its session is not ended for what is unsaved while a person has it (#3060 FR-035).
    let by_person = seen.by_person && record.over != Some(Over::Deleted);
    if linked && by_person {
        if !matches!(seen.session, Some(SessionSeen::InTurn | SessionSeen::Idle)) {
            return Stepped::stay(record);
        }
    } else if linked {
        let waited = seen.now.saturating_sub(record.over_at.unwrap_or(seen.now));
        let may_go_on = record.over != Some(Over::Deleted) && waited < bounds.last_turn;
        match seen.session {
            Some(SessionSeen::InTurn) if may_go_on => return Stepped::stay(record),
            Some(SessionSeen::InTurn | SessionSeen::Idle) => {
                return Stepped::ask(record, Effect::EndSession)
            }
            // Whether a turn runs cannot be told: as long as one may, nothing is done (FR-003).
            None if waited < bounds.last_turn => return Stepped::stay(record),
            None if seen.unsaved.is_none() => {
                return Stepped::new(record.clone(), vec![Effect::EndSession, Effect::Check])
            }
            None | Some(SessionSeen::Ended) => {}
        }
    }
    let kept = |left: Option<&String>| Stepped {
        // One without unsaved work is a person's alone to know of.
        change: left.map(|_| Change::Kept),
        ..Stepped::stay(&WorkerRecord {
            state: WorkerState::Kept,
            unsaved: left.cloned(),
            checked_at: Some(seen.now),
            unlinked_since: None,
            by_hand: record.by_hand || by_person,
            active_at: by_person.then_some(seen.now).or(record.active_at),
            ..record.clone()
        })
    };
    match &seen.unsaved {
        Some(UnsavedSeen::Nothing) if linked && by_person => kept(None),
        Some(UnsavedSeen::Nothing) if linked => released(record, seen),
        Some(UnsavedSeen::Left(left)) if linked => kept(Some(left)),
        // It is asked for again for a while before the files are kept for it (FR-002).
        Some(UnsavedSeen::Unknown(why)) => {
            let first = record.checked_at.filter(|_| record.unsaved.is_some());
            let first = first.unwrap_or(seen.now);
            if seen.now.saturating_sub(first) >= bounds.unread {
                return kept(Some(why));
            }
            Stepped::stay(&WorkerRecord {
                unsaved: Some(why.clone()),
                checked_at: Some(first),
                ..record.clone()
            })
        }
        // It was away when this look began, and answers: the next look finds it linked, and ends its
        // session before it reads.
        Some(UnsavedSeen::Nothing | UnsavedSeen::Left(_)) => Stepped::stay(record),
        // An offline daemon is asked too: the answer says that it could not be read.
        None => Stepped::ask(record, Effect::Check),
    }
}

/// Nothing is unsaved: the pod is given back.
pub(super) fn released(record: &WorkerRecord, seen: &Seen) -> Stepped {
    let record = WorkerRecord {
        state: WorkerState::Releasing,
        unsaved: None,
        checked_at: Some(seen.now),
        ..record.clone()
    };
    let effects = remove(&record);
    Stepped::new(record, effects)
}

fn releasing(record: &WorkerRecord, seen: &Seen) -> Stepped {
    match removal(record, seen) {
        Removal::Wait => Stepped::stay(record),
        Removal::Ask(effect) => Stepped::ask(record, effect),
        Removal::Gone => Stepped {
            change: Some(Change::Released),
            ..Stepped::stay(record)
        },
    }
}

enum Removal {
    /// The instance could not be read.
    Wait,
    Ask(Effect),
    /// Neither the instance nor its registration is left.
    Gone,
}

fn removal(record: &WorkerRecord, seen: &Seen) -> Removal {
    let Some(instance) = &record.instance else {
        return Removal::Gone;
    };
    match &seen.instance {
        None => Removal::Wait,
        Some(InstanceSeen::Absent) if seen.revoked => Removal::Gone,
        Some(InstanceSeen::Absent) => Removal::Ask(Effect::Revoke(instance.clone())),
        Some(_) => Removal::Ask(Effect::Remove(instance.clone())),
    }
}
