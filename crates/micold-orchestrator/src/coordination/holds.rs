//! Tasks on hold and tasks that run first (#2956): what is stored of an order and who gave it.

use micold_core::access::audit::NewAuditEntry;
use micold_core::coordination::board::{FirstMark, Item, Slot, StartState, WaitCause};
use micold_core::fleet::store::UnitStore;
use micold_core::platform::client_api::messages::{
    OrderedBy as OrderedByRow, RequestBody, TaskHold as TaskHoldRow, TaskRow,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::beside_store::{Beside, LastStart};
use super::board::{change_beside, judged, Projects};
use super::board_store::Loaded;
use super::messages::{event, Pointer};
use super::queue::{internal, refusal, waiting, QueueEnv};
use super::queue_store::{SqlQueueStore, StoredTask};
use crate::trackers::tokens::TokenService;

/// The event of a coordinator whose task a user put on hold (FR-023).
pub const TASK_ON_HOLD_EVENT: &str = "task_on_hold";
/// The event of a coordinator whose task a user resumed.
pub const TASK_RESUMED_EVENT: &str = "task_resumed";

/// Who put a task on hold, resumed it or marked it first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OrderedBy {
    /// A user.
    User {
        /// Their id.
        user: String,
        /// The name shown.
        name: String,
    },
    /// The task's coordinator, for the user it talks to.
    Coordinator {
        /// Its id.
        coordinator: String,
    },
}

impl OrderedBy {
    /// The user of an id and a name.
    fn of_user((user, name): (String, String)) -> Self {
        Self::User { user, name }
    }

    /// Who an audit entry names.
    fn actor(&self) -> String {
        match self {
            Self::User { user, .. } => user.clone(),
            Self::Coordinator { coordinator } => format!("coordinator:{coordinator}"),
        }
    }

    /// The name an event gives.
    fn name(&self) -> &str {
        match self {
            Self::User { name, .. } => name,
            Self::Coordinator { .. } => "you",
        }
    }

    /// Whether it was the user or the coordinator, as a worker reads it.
    pub(super) fn role(&self) -> &'static str {
        match self {
            Self::User { .. } => "user",
            Self::Coordinator { .. } => "coordinator",
        }
    }

    fn row(&self) -> OrderedByRow {
        match self {
            Self::User { name, .. } => OrderedByRow::User { name: name.clone() },
            Self::Coordinator { .. } => OrderedByRow::Coordinator,
        }
    }
}

/// The hold of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    /// Since when, Unix seconds.
    pub at: i64,
    /// Who gave it.
    pub by: OrderedBy,
    /// The task that was run first with it.
    pub for_task: Option<String>,
}

impl Hold {
    /// What the board shows of it; `stopping`: its worker still runs.
    pub(super) fn row(&self, stopping: bool) -> TaskHoldRow {
        TaskHoldRow {
            since: self.at,
            by: self.by.row(),
            for_task: self.for_task.clone(),
            stopping,
        }
    }
}

/// The mark of a task that runs first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct First {
    /// The highest goes before the others.
    pub order: u64,
    /// Since when, Unix seconds.
    pub at: i64,
    /// Who gave it.
    pub by: OrderedBy,
}

/// What the worker is told about a hold once its task goes on (research R7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldNote {
    /// Since when it was on hold, Unix seconds.
    pub held_at: i64,
    /// Who gave the hold.
    pub by: OrderedBy,
    /// When it was resumed, Unix seconds.
    pub resumed_at: Option<i64>,
    /// Whether the hold cut off a turn.
    pub cut_off: bool,
    /// Set once the worker was told: what that covered.
    #[serde(default)]
    pub told: Option<Told>,
}

/// What the one message after a resume told, so that nothing tells it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    /// The last move into PLAN or IMPLEMENT.
    pub seq: i64,
    /// The report whose checks failed again, Unix milliseconds.
    pub report: Option<i64>,
}

impl HoldNote {
    /// The resume, while the worker was not told of it.
    pub fn untold(&self) -> Option<i64> {
        self.resumed_at.filter(|_| self.told.is_none())
    }

    /// Whether the message after the resume tells, or told, the move `seq`.
    pub(super) fn covers_move(&self, seq: i64) -> bool {
        self.told.is_none_or(|told| seq <= told.seq)
    }

    /// The same for the report made at `at`.
    pub(super) fn covers_report(&self, at: i64) -> bool {
        self.told
            .is_none_or(|told| told.report.is_some_and(|told| at <= told))
    }
}

impl Loaded {
    /// Puts the open task `id` on hold: its slot is free, its mark is gone. Whether anything
    /// changed; a held task stays as it is.
    pub fn hold(&mut self, id: &str, by: &OrderedBy, for_task: Option<&str>, now: i64) -> bool {
        if !self.item_mut(id).is_some_and(Item::hold) {
            return false;
        }
        self.ordered(id, |t| {
            t.first = None;
            t.hold = Some(Hold {
                at: now,
                by: by.clone(),
                for_task: for_task.map(str::to_owned),
            });
            if t.unit.is_some() {
                // One that was held again before its worker was told of the first hold.
                let cut_off = t.hold_note.as_ref();
                let cut_off = cut_off.is_some_and(|n| n.cut_off && n.told.is_none());
                t.hold_note = Some(HoldNote {
                    held_at: now,
                    by: by.clone(),
                    resumed_at: None,
                    cut_off,
                    told: None,
                });
            }
        });
        true
    }

    /// Takes the hold of `id` away. Whether it had one.
    pub fn resume(&mut self, id: &str, now: i64) -> bool {
        if !self.item_mut(id).is_some_and(|i| i.resume(now)) {
            return false;
        }
        self.ordered(id, |t| {
            t.hold = None;
            if let Some(note) = t.hold_note.as_mut().filter(|n| n.told.is_none()) {
                note.resumed_at = Some(now);
            }
        });
        true
    }

    /// The resumed task `id` found no room for its worker after all, as another session took it between
    /// the look and the start: it waits again, since `since`, and frees its slot.
    pub(super) fn waits_again(&mut self, id: &str, since: i64) {
        if let Some(rooms) = &mut self.board.rooms {
            // The place this run's look showed is gone.
            rooms.needs.remove(id);
        }
        let open = self.item_mut(id).and_then(Item::open_mut);
        if let Some(open) = open.filter(|o| o.slot == Slot::Taken) {
            open.slot = Slot::AfterHold { since };
        }
    }

    /// Makes the open task `id` the one marked first last, resumed when it was on hold and with a
    /// failed start forgotten.
    pub fn run_first(&mut self, id: &str, by: &OrderedBy, now: i64) {
        self.resume(id, now);
        let marks = self.tasks.iter().filter_map(|t| t.first.as_ref());
        let order = marks.map(|f| f.order).max().unwrap_or(0) + 1;
        let Some(item) = self.item_mut(id).filter(|i| i.open().is_some()) else {
            return;
        };
        item.first = Some(FirstMark { order });
        if item.start == StartState::Failed {
            item.start = StartState::Ready;
        }
        self.ordered(id, |t| {
            t.first = Some(First {
                order,
                at: now,
                by: by.clone(),
            });
            t.held = false;
            if t.last_start == Some(LastStart::Failed) {
                (t.last_start, t.start_cause) = (None, None);
            }
        });
    }

    /// Takes the first mark of `id` away. Whether it had one.
    pub fn clear_first(&mut self, id: &str) -> bool {
        let had = self.item_mut(id).and_then(|i| i.first.take()).is_some();
        if had {
            self.ordered(id, |t| t.first = None);
        }
        had
    }

    /// Changes the stored task `id` for one order of a person.
    fn ordered(&mut self, id: &str, change: impl FnOnce(&mut StoredTask)) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            t.orders += 1;
            change(t);
        }
    }
    /// Keeps the event and the audit entry of the order just given to `id`: both are stored with it.
    /// Its own coordinator is told nothing of what it ordered itself.
    fn tell_order(&mut self, id: &str, by: &OrderedBy, order: &Order, now: i64) {
        let Some(t) = self.task(id) else {
            return;
        };
        let said = matches!(by, OrderedBy::User { .. }).then(|| {
            let body = json!({
                "task": id,
                "title": t.task.title,
                "by": by.name(),
                "held": [],
                "next": order.next,
            });
            event(
                &t.task.coordinator,
                None,
                None,
                &format!("{}:{id}:{}", order.event, t.orders),
                order.event,
                &format!("{}: {}", order.event.replace('_', " "), t.task.title),
                &body.to_string(),
            )
        });
        let detail = t.hold.as_ref().and_then(|h| h.for_task.as_ref());
        let detail = detail.map(|first| format!("for={first}"));
        let at = u64::try_from(now).unwrap_or(0);
        let detail = detail.unwrap_or_default();
        let audited = NewAuditEntry::new(at, &by.actor(), order.action, id, &detail);
        self.told.extend(said);
        match audited {
            Ok(entry) => self.audited.push(entry),
            Err(error) => tracing::warn!(%error, task = id, "an order was not audited"),
        }
    }
}

/// What an order is called where it is told and audited.
struct Order {
    event: &'static str,
    action: &'static str,
    next: &'static str,
}

const HOLD: Order = Order {
    event: TASK_ON_HOLD_EVENT,
    action: "task.hold",
    next:
        "it is not dead: do not restart, replace or close it, and do not start its work elsewhere. \
           Only the user's word takes the hold away",
};
const RESUME: Order = Order {
    event: TASK_RESUMED_EVENT,
    action: "task.resume",
    next: "its worker goes on by itself once the room it needs is free",
};

/// One order about the unfinished task `task`, in one board transaction with all it leads to.
/// `give` says whether it changed anything.
fn ordered(
    env: &QueueEnv<'_>,
    by: &OrderedBy,
    task: &str,
    order: &Order,
    give: impl FnOnce(&mut Loaded) -> bool,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let edit = |b: &mut Loaded| {
        let t = b.task(task);
        let t = t.ok_or_else(|| refusal("not_found", "no such task"))?;
        if !t.is_open() {
            return Err(refusal("task_finished", "the task has ended"));
        }
        if give(b) {
            b.tell_order(task, by, order, env.now);
        }
        Ok(())
    };
    let none = Beside::default();
    let done = change_beside(env, &Projects::default(), None, &none, None, edit)?;
    let Some((out, pointers)) = done else {
        return Ok(Vec::new());
    };
    judged(env, out, pointers).map(|((), pointers)| pointers)
}

/// Puts `task` on hold (FR-001). A held one stays as it is. **Blocking.**
pub fn hold(
    env: &QueueEnv<'_>,
    by: &OrderedBy,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    ordered(env, by, task, &HOLD, |b| b.hold(task, by, None, env.now))
}

/// Takes the hold of `task` away (FR-011). One without a hold stays as it is. **Blocking.**
pub fn resume(
    env: &QueueEnv<'_>,
    by: &OrderedBy,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    ordered(env, by, task, &RESUME, |b| b.resume(task, env.now))
}

impl TokenService {
    /// A user puts `task` on hold (`hold_task`); `by` is the user's id and name. Wakes the feed.
    /// **Blocking.**
    pub fn hold_as_user(
        &self,
        by: (String, String),
        task: &str,
    ) -> Result<(TaskRow, Option<Pointer>), CoordinatorCallError> {
        let by = OrderedBy::of_user(by);
        self.changed_by_user(task, hold(&self.queue_env(), &by, task))
    }

    /// A user resumes `task` (`resume_task`). Wakes the feed. **Blocking.**
    pub fn resume_as_user(
        &self,
        by: (String, String),
        task: &str,
    ) -> Result<(TaskRow, Option<Pointer>), CoordinatorCallError> {
        let by = OrderedBy::of_user(by);
        self.changed_by_user(task, resume(&self.queue_env(), &by, task))
    }
}

/// A worker as a request or a call names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named<'a> {
    /// By its session.
    Session(&'a str),
    /// By its unit.
    Unit(&'a str),
}

/// The worker whose session `request` would start or put input into: refused while its task is on hold
/// or waits for room after it (contracts/client-api.md *Changed answers*). There is no wildcard: a
/// request that is added has to say here which it is.
pub fn wakes(request: &RequestBody) -> Option<Named<'_>> {
    match request {
        RequestBody::SendPrompt { session, .. }
        | RequestBody::RestartSession { session, .. }
        | RequestBody::OpenTerminal { session, .. }
        | RequestBody::TerminalInput { session, .. }
        | RequestBody::AnswerPermission { session, .. } => Some(Named::Session(session)),
        RequestBody::StartWorkerSession { unit } => Some(Named::Unit(unit)),
        RequestBody::Ping
        | RequestBody::ListDaemons
        | RequestBody::ListDaemonDetails
        | RequestBody::ForgetDaemon { .. }
        | RequestBody::ReconnectDaemon { .. }
        | RequestBody::CreateEnrollmentToken { .. }
        | RequestBody::ListEnrollmentTokens
        | RequestBody::RevokeEnrollmentToken { .. }
        | RequestBody::RevokeDaemon { .. }
        | RequestBody::ListUsers
        | RequestBody::ListProvisioners
        | RequestBody::ListProvisionedDaemons
        | RequestBody::AddProvisionedDaemon { .. }
        | RequestBody::EditProvisionedDaemon { .. }
        | RequestBody::StartProvisionedDaemon { .. }
        | RequestBody::StopProvisionedDaemon { .. }
        | RequestBody::RemoveProvisionedDaemon { .. }
        | RequestBody::GetStartAttempt { .. }
        | RequestBody::ReplaceProvisionedDaemon { .. }
        | RequestBody::InviteCreate { .. }
        | RequestBody::UserSetRole { .. }
        | RequestBody::UserRemove { .. }
        | RequestBody::IdentityUnlink { .. }
        | RequestBody::ListSessions
        | RequestBody::ReadSession { .. }
        | RequestBody::Subscribe { .. }
        | RequestBody::ListProviders { .. }
        | RequestBody::CreateSession { .. }
        | RequestBody::EndSession { .. }
        | RequestBody::DismissLostToOom { .. }
        | RequestBody::RenameSession { .. }
        | RequestBody::CloseTerminal { .. }
        | RequestBody::TerminalResize { .. }
        | RequestBody::OpenTranscript { .. }
        | RequestBody::CloseTranscript { .. }
        | RequestBody::AnswerConfirmation { .. }
        | RequestBody::SetPermissionMode { .. }
        | RequestBody::SetEffort { .. }
        | RequestBody::SetModel { .. }
        | RequestBody::ReportView { .. }
        | RequestBody::AddProject { .. }
        | RequestBody::ForgetProject { .. }
        | RequestBody::ListBranches { .. }
        | RequestBody::ListIssues { .. }
        | RequestBody::ReviewStatus { .. }
        | RequestBody::ListChanges { .. }
        | RequestBody::ListPrChanges { .. }
        | RequestBody::PrFileDiff { .. }
        | RequestBody::GetReview { .. }
        | RequestBody::EditReview { .. }
        | RequestBody::SetReviewed { .. }
        | RequestBody::SendReview { .. }
        | RequestBody::FileDiff { .. }
        | RequestBody::ListTickets { .. }
        | RequestBody::GetSettings { .. }
        | RequestBody::GetPlanUsage { .. }
        | RequestBody::RefreshClaudeState { .. }
        | RequestBody::RenderPromptTemplate { .. }
        | RequestBody::UpdateSettings { .. }
        | RequestBody::GetStartup { .. }
        | RequestBody::GetStartupScript { .. }
        | RequestBody::SetStartupScript { .. }
        | RequestBody::GetDaemonEnvAllowlist { .. }
        | RequestBody::SetDaemonEnvAllowlist { .. }
        | RequestBody::DismissEnvNotice { .. }
        | RequestBody::GetJiraToken { .. }
        | RequestBody::SetJiraToken { .. }
        | RequestBody::GetGithubTokens { .. }
        | RequestBody::GetHeldTokens { .. }
        | RequestBody::ListInterruptedTasks
        | RequestBody::RestartTask { .. }
        | RequestBody::SetGithubTokens { .. }
        | RequestBody::SetGithubToken { .. }
        | RequestBody::ListGithubTokens
        | RequestBody::AddGithubToken { .. }
        | RequestBody::ReplaceGithubToken { .. }
        | RequestBody::RemoveGithubToken { .. }
        | RequestBody::MapProjectToken { .. }
        | RequestBody::ListUpstreamCredentials
        | RequestBody::AddUpstreamCredential { .. }
        | RequestBody::ReplaceUpstreamCredential { .. }
        | RequestBody::RemoveUpstreamCredential { .. }
        | RequestBody::MapProjectUpstreams { .. }
        | RequestBody::ListProjectRegistry
        | RequestBody::ListCoordinators
        | RequestBody::AddProjectRepository { .. }
        | RequestBody::RemoveProjectRepository { .. }
        | RequestBody::SetProjectHarness { .. }
        | RequestBody::ListProjectWarnings { .. }
        | RequestBody::ListQuestions { .. }
        | RequestBody::ListChildren { .. }
        | RequestBody::ListQueue { .. }
        | RequestBody::ReorderQueueTask { .. }
        | RequestBody::CancelQueueTask { .. }
        | RequestBody::HoldTask { .. }
        | RequestBody::ResumeTask { .. }
        | RequestBody::RemoveTaskDependency { .. }
        | RequestBody::DecideTask { .. }
        | RequestBody::RetryMerge { .. }
        | RequestBody::GetTaskPlan { .. }
        | RequestBody::ListPrs { .. }
        | RequestBody::AnswerQuestion { .. }
        | RequestBody::DismissQuestion { .. }
        | RequestBody::UpdateProject { .. }
        | RequestBody::DeleteProject { .. }
        | RequestBody::SetProjectJiraToken { .. }
        | RequestBody::CreateCoordinator { .. }
        | RequestBody::SetCoordinatorProjects { .. }
        | RequestBody::StartCoordinatorSession { .. }
        | RequestBody::StartCoordinator { .. }
        | RequestBody::RemoveCoordinator { .. }
        | RequestBody::DiscardWorkerPod { .. }
        | RequestBody::GetCoordinatorRuntime { .. }
        | RequestBody::DismissTrackerNotice { .. }
        | RequestBody::GetLabelMapping { .. }
        | RequestBody::SetLabelMapping { .. }
        | RequestBody::GetProjectSetup { .. }
        | RequestBody::SetProjectSetup { .. }
        | RequestBody::RunSetup { .. }
        | RequestBody::StopSetup { .. }
        | RequestBody::OpenSetup { .. }
        | RequestBody::CloseSetup { .. }
        | RequestBody::CreateWorktree { .. } => None,
    }
}

/// The room that `cause` waits for, in words.
fn room_words(cause: Option<&WaitCause>) -> String {
    match cause {
        Some(WaitCause::Phase { phase }) => format!("a place in {}", phase.label()),
        Some(WaitCause::Machine) => "room on its machine".to_owned(),
        _ => "the room it needs".to_owned(),
    }
}

/// Refuses what would start the session of the worker `named`, or put input into it, while its task is
/// on hold or waits for room after a hold (FR-005, FR-014). What cannot be read is refused. **Blocking.**
///
/// # Errors
///
/// `on_hold`, `waits_for_room` with the room, or `internal`.
pub fn guard(
    queue: &SqlQueueStore,
    units: &dyn UnitStore,
    named: Named<'_>,
) -> Result<(), CoordinatorCallError> {
    let Some((task, on_hold)) = queue.held_worker(named).map_err(internal)? else {
        return Ok(());
    };
    if on_hold {
        return Err(refusal(
            "on_hold",
            "the task of this worker is on hold: resume the task first",
        ));
    }
    let units = units.units().map_err(internal)?;
    let loaded = queue.board(&units).map_err(internal)?;
    let cause = loaded.task(&task).and_then(|t| waiting(t, &loaded));
    Err(refusal(
        "waits_for_room",
        format!(
            "the task of this worker was resumed and waits for {}: it goes on by itself",
            room_words(cause.as_ref())
        ),
    ))
}

/// Refuses what the worker `unit` reports, asks or records while its task is on hold: what was accepted
/// before counts (FR-006). **Blocking.**
///
/// # Errors
///
/// `on_hold`, or `internal`.
pub fn worker_may_act(queue: &SqlQueueStore, unit: &str) -> Result<(), CoordinatorCallError> {
    match queue.held_worker(Named::Unit(unit)).map_err(internal)? {
        Some((_, true)) => Err(refusal(
            "on_hold",
            "your task was put on hold: stop now, you are told when it goes on",
        )),
        _ => Ok(()),
    }
}

/// The code of `refused` when [`guard`] refused for a hold.
pub(super) fn waits_code(refused: &CoordinatorCallError) -> Option<&'static str> {
    let codes = ["on_hold", "waits_for_room"];
    codes.into_iter().find(|code| *code == refused.code)
}

/// `value`, with the mark `code` of a worker that reads it later.
pub(super) fn read_later(value: &mut serde_json::Value, code: &str) {
    value[code] = json!(true);
    value["next"] = json!("the worker reads it when the task goes on");
}
