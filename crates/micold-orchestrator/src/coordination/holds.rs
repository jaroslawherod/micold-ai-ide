//! Tasks on hold and tasks that run first (#2956): what is stored of an order and who gave it.

use micold_core::access::audit::NewAuditEntry;
use std::collections::BTreeMap;

use micold_core::coordination::board::{
    self, comes_after, FirstMark, Gate, Item, Kind, Lacks, MoveCause, Obstacle, Phase, Pool, Slot,
    StartState, WaitCause,
};
use micold_core::coordination::briefing::{orders_paragraph, HeldTask};
use micold_core::coordination::unit::StoredUnit;
use micold_core::coordination::worker_pod::{Ended, WorkerState};
use micold_core::fleet::store::UnitStore;
use micold_core::platform::client_api::messages::{
    FirstLacks, FirstRoom, FullRoom, OrderedBy as OrderedByRow, RequestBody, RoomKind, Snapshot,
    Taker as TakerRow, TaskFirst, TaskHold as TaskHoldRow, TaskName, TaskRow,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::beside_store::{Beside, LastStart};
use super::board::{change_beside, judged, Projects};
use super::board_sessions::location_of;
use super::board_store::Loaded;
use super::messages::{event, Pointer};
use super::queue::{internal, loaded, one_value, phase_row, refusal, waiting, QueueEnv, Sessions};
use super::queue_store::{SqlQueueStore, StoredTask};
use super::worker_pods_store::PodWrite;
use crate::coordination::service::CoordinationService;

/// The event of a coordinator whose task a user put on hold (FR-023).
pub const TASK_ON_HOLD_EVENT: &str = "task_on_hold";
/// The event of a coordinator whose task a user resumed.
pub const TASK_RESUMED_EVENT: &str = "task_resumed";

/// The event of a coordinator whose task a user made run first (FR-023).
pub const TASK_FIRST_EVENT: &str = "task_first";
/// The event of a coordinator whose task a user took that mark from.
pub const TASK_FIRST_REMOVED_EVENT: &str = "task_first_removed";
/// The event of a coordinator with tasks that were held for a first task that is over, or lost its mark.
pub const STILL_ON_HOLD_EVENT: &str = "still_on_hold";
/// The most tasks that one order puts on hold.
const MAX_HELD_AT_ONCE: usize = 200;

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
    pub(super) fn name(&self) -> &str {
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
        // Nothing in a pod that is still starting is anybody's work: the start ends as a cancelled one
        // does, and the task keeps its position (FR-031).
        if let Some(row) = self.starting.remove(id) {
            if let Some(ended) = row.ended(Ended::Closed, now) {
                self.pods.push(PodWrite::put(&row, ended));
                self.enter(id, Phase::Todo, MoveCause::HeldAtStart, now);
            }
        }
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
    /// `held`: the tasks that the order put on hold for it.
    fn tell_order(&mut self, id: &str, by: &OrderedBy, order: &Order, held: &[&str], now: i64) {
        let Some(t) = self.task(id) else {
            return;
        };
        let held: Vec<_> = held
            .iter()
            .filter_map(|held| self.task(held))
            .map(|t| json!({"task": t.task.id, "title": t.task.title}))
            .collect();
        let said = matches!(by, OrderedBy::User { .. }).then(|| {
            let body = json!({
                "task": id,
                "title": t.task.title,
                "by": by.name(),
                "held": held,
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

impl Loaded {
    /// Keeps one message for each coordinator with tasks that are still on hold for a first task that
    /// ended, or lost its mark, against `before` (FR-023).
    pub(super) fn tell_still_held(&mut self, before: &[StoredTask]) {
        let over = self.tasks.iter().zip(before);
        let over = over.filter(|(t, old)| old.first.is_some() && t.first.is_none());
        let mut told = Vec::new();
        for (first, _) in over {
            let id = &first.task.id;
            let mut held: BTreeMap<&str, Vec<&StoredTask>> = BTreeMap::new();
            for t in self.tasks.iter().filter(|t| t.is_open()) {
                if t.hold.as_ref().and_then(|h| h.for_task.as_ref()) == Some(id) {
                    held.entry(&t.task.coordinator).or_default().push(t);
                }
            }
            for (coordinator, tasks) in held {
                let row = |t: &&StoredTask| {
                    json!({
                        "task": t.task.id,
                        "title": t.task.title,
                        "phase": t.phase_text(),
                        "since": t.hold.as_ref().map(|h| h.at),
                    })
                };
                let body = json!({
                    "first": {"task": id, "title": first.task.title},
                    "tasks": tasks.iter().map(row).collect::<Vec<_>>(),
                    "next": "ask the user whether they go on; resume_task takes the hold away",
                });
                told.push(event(
                    coordinator,
                    None,
                    None,
                    &format!("{STILL_ON_HOLD_EVENT}:{id}:{}:{coordinator}", first.orders),
                    STILL_ON_HOLD_EVENT,
                    &format!("still on hold after: {}", first.task.title),
                    &body.to_string(),
                ));
            }
        }
        self.told.extend(told);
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
const FIRST: Order = Order {
    event: TASK_FIRST_EVENT,
    action: "task.first",
    next:
        "it goes before every other task that waits for the same room: it starts, or goes on, by \
           itself. The tasks in `held` stay on hold until the user resumes them",
};
const FIRST_REMOVED: Order = Order {
    event: TASK_FIRST_REMOVED_EVENT,
    action: "task.first_removed",
    next: "it takes its turn among the other tasks again",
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
            b.tell_order(task, by, order, &[], env.now);
        }
        Ok(())
    };
    stored(env, edit)
}

/// One board transaction with the order `edit`, and the events and audit entries it keeps.
fn stored(
    env: &QueueEnv<'_>,
    edit: impl FnOnce(&mut Loaded) -> Result<(), CoordinatorCallError>,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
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

/// Takes the mark of `task` that it runs first away (FR-015). **Blocking.**
pub fn clear_first(
    env: &QueueEnv<'_>,
    by: &OrderedBy,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    ordered(env, by, task, &FIRST_REMOVED, |b| b.clear_first(task))
}

/// Makes `task` run before all others and puts the tasks of `hold` on hold for it, in one step (FR-019,
/// FR-020). One of `hold` that is over, unknown or on hold already is passed over. **Blocking.**
pub fn run_first(
    env: &QueueEnv<'_>,
    by: &OrderedBy,
    task: &str,
    hold: &[String],
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    if hold.len() > MAX_HELD_AT_ONCE {
        return Err(refusal(
            "invalid_argument",
            format!("at most {MAX_HELD_AT_ONCE} tasks can be put on hold at once"),
        ));
    }
    if hold.iter().any(|id| id == task) {
        return Err(refusal(
            "invalid_argument",
            "the task that runs first cannot be put on hold for itself",
        ));
    }
    stored(env, |b| {
        let t = b.task(task);
        let t = t.ok_or_else(|| refusal("not_found", "no such task"))?;
        if !t.is_open() {
            return Err(refusal("task_finished", "the task has ended"));
        }
        let item = b.board.item(task);
        let before = |id: &String| item.is_some_and(|i| comes_after(&b.board, i, id));
        if let Some(before) = hold.iter().find(|id| before(id)) {
            let title = b.task(before).map_or("", |t| t.task.title.as_str());
            return Err(refusal(
                "held_dependency",
                format!("the task comes after \"{title}\", which cannot be put on hold for it"),
            ));
        }
        let mut held = Vec::new();
        for id in hold {
            if b.hold(id, by, Some(task), env.now) {
                b.tell_order(id, by, &HOLD, &[], env.now);
                held.push(id.as_str());
            }
        }
        b.run_first(task, by, env.now);
        b.tell_order(task, by, &FIRST, &held, env.now);
        Ok(())
    })
}

/// What of the board needs a person before `t` goes on.
fn needs_person(t: &StoredTask, loaded: &Loaded) -> bool {
    let gate = loaded.gate(&t.task.id);
    !t.blocks().is_empty()
        || matches!(
            gate,
            Gate::Decision | Gate::GithubReview | Gate::GithubRule | Gate::Refused(_)
        ) && t.place_in(Phase::ReviewShip)
}

/// `room` as the clients read it.
fn room_rows(
    room: board::FirstRoom,
    loaded: &Loaded,
    sessions: &Sessions,
) -> (Vec<FullRoom>, Vec<TakerRow>) {
    let full = room.full.into_iter().map(|full| FullRoom {
        room: match full.kind {
            Kind::Phase { project, phase } => RoomKind::Phase { project, phase },
            Kind::AllProjects => RoomKind::AllProjects,
            Kind::Host(pools) if pools.contains(&Pool::Pods) => RoomKind::Pods,
            Kind::Host(_) => RoomKind::Machine,
        },
        count: full.count,
        limit: full.limit,
        short: full.short,
        outside: full.outside.into_iter().collect(),
    });
    let takers = room.takers.into_iter().filter_map(|taker| {
        let t = loaded.task(&taker.task)?;
        let unit = t.unit.as_ref().and_then(|unit| sessions.get(unit));
        Some(TakerRow {
            task: taker.task,
            title: t.task.title.clone(),
            project: t.task.project.clone(),
            coordinator: t.task.coordinator.clone(),
            phase: phase_row(t),
            busy: t.blocks().is_empty()
                && unit.is_some_and(|(session, parked)| session.is_some() && !parked),
            first: t.first.is_some(),
            needs_person: needs_person(t, loaded),
            frees: taker
                .frees
                .into_iter()
                .filter_map(|index| u32::try_from(index).ok())
                .collect(),
            pickable: taker.pickable,
        })
    });
    (full.collect(), takers.collect())
}

/// The mark of `t` that it runs first, as the clients read it.
pub(super) fn first_row(t: &StoredTask, loaded: &Loaded, sessions: &Sessions) -> Option<TaskFirst> {
    let first = t.first.as_ref()?;
    let marks = loaded.tasks.iter().filter_map(|t| t.first.as_ref());
    let before = marks.filter(|other| other.order > first.order).count();
    let item = loaded.board.item(&t.task.id)?;
    let lacks = board::lacks(&loaded.board, item).and_then(|lacks| {
        Some(match lacks {
            Lacks::Room(room) => {
                let (full, takers) = room_rows(room, loaded, sessions);
                FirstLacks::Room { full, takers }
            }
            Lacks::Obstacle(Obstacle::Dependency) => {
                let after = t.task.after.as_ref().and_then(|a| loaded.task(a));
                FirstLacks::Dependency {
                    on_hold: after.is_some_and(StoredTask::on_hold),
                }
            }
            Lacks::Obstacle(Obstacle::Blocked) => FirstLacks::Blocked,
            Lacks::Obstacle(Obstacle::CoordinatorStopped) => FirstLacks::CoordinatorStopped,
            Lacks::Obstacle(Obstacle::StartFailed) => FirstLacks::StartFailed,
            Lacks::Obstacle(Obstacle::NoSpace { next_try }) => FirstLacks::NoSpace { next_try },
            Lacks::Obstacle(Obstacle::CoordinatorFirst) => FirstLacks::CoordinatorFirst,
            Lacks::Obstacle(Obstacle::Unreachable) => FirstLacks::Unreachable,
            // Told with the kinds of room.
            Lacks::Obstacle(Obstacle::Outside(_)) => return None,
        })
    });
    Some(TaskFirst {
        place: u32::try_from(before + 1).unwrap_or(u32::MAX),
        since: first.at,
        by: first.by.row(),
        lacks,
    })
}

/// That mark as `list_queue` returns it to the coordinator of `t`.
pub(super) fn first_value(t: &StoredTask, loaded: &Loaded) -> Option<Value> {
    let row = first_row(t, loaded, &Sessions::new())?;
    let mut lacks = json!(row.lacks);
    if let Some(FirstLacks::Room { full, takers }) = &row.lacks {
        lacks = room_value(full, takers, &t.task.coordinator);
        lacks["cause"] = json!("room");
    }
    Some(json!({ "place": row.place, "lacks": lacks }))
}

/// What is `full` and which tasks have it, as `coordinator` reads it: the tasks of the others are a
/// number per phase (contracts/agent-tools.md).
fn room_value(full: &[FullRoom], takers: &[TakerRow], coordinator: &str) -> Value {
    let (mine, others): (Vec<_>, Vec<_>) =
        takers.iter().partition(|t| t.coordinator == coordinator);
    let mine: Vec<Value> = mine
        .into_iter()
        .map(|t| {
            json!({
                "task": t.task,
                "title": t.title,
                "phase": t.phase,
                "runs_first": t.first,
                "needs_person": t.needs_person,
                "frees": t.frees,
                "can_be_held": t.pickable,
            })
        })
        .collect();
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for t in others {
        let phase = json!(t.phase);
        *counts
            .entry(phase.as_str().unwrap_or_default().to_owned())
            .or_default() += 1;
    }
    json!({ "full": full, "tasks": mine, "tasks_of_other_coordinators": counts })
}

/// `run_task_first` of `coordinator` for its open `task`: without `hold` and without room nothing
/// changes, and the answer asks for the choice, which is the user's. **Blocking.**
pub(super) fn run_first_for(
    env: &QueueEnv<'_>,
    coordinator: &str,
    task: &str,
    hold: Option<&[String]>,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    let room = |loaded: &Loaded| {
        let room = first_room(task, loaded, &Sessions::new())?;
        let mut value = room_value(&room.full, &room.takers, coordinator);
        value["after"] = json!(room.after);
        Ok::<_, CoordinatorCallError>((room.full.is_empty(), value))
    };
    if hold.is_none() {
        let (free, room) = room(&loaded(env)?)?;
        if !free {
            let answer = json!({
                "task": one_value(env, task)?,
                "needs_choice": true,
                "room": room,
                "next": "ask the user which of these tasks to put on hold, then call run_task_first \
                         again with their ids in hold; hold [] marks the task without holding one",
            });
            return Ok((answer, Vec::new()));
        }
    }
    let by = OrderedBy::Coordinator {
        coordinator: coordinator.to_owned(),
    };
    let pointers = run_first(env, &by, task, hold.unwrap_or_default())?;
    let (_, room) = room(&loaded(env)?)?;
    Ok((
        json!({ "task": one_value(env, task)?, "room": room }),
        pointers,
    ))
}

/// What a new session of `coordinator` is told of its tasks on hold and its first tasks (FR-022).
/// **Blocking.**
pub(super) fn briefed_orders(
    env: &QueueEnv<'_>,
    coordinator: &str,
) -> Result<String, CoordinatorCallError> {
    let mine = env.queue.list(Some(coordinator)).map_err(internal)?;
    let open = || mine.iter().filter(|t| t.is_open());
    let held = open().filter_map(|t| {
        let hold = t.hold.as_ref()?;
        Some(HeldTask {
            id: t.task.id.clone(),
            title: t.task.title.clone(),
            by: hold.by.name().to_owned(),
            since: hold.at,
        })
    });
    let mut first: Vec<_> = open()
        .filter_map(|t| Some((t.first.as_ref()?.order, t)))
        .collect();
    first.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
    let first = first
        .into_iter()
        .map(|(_, t)| (t.task.id.clone(), t.task.title.clone()));
    Ok(orders_paragraph(
        &held.collect::<Vec<_>>(),
        &first.collect::<Vec<_>>(),
    ))
}

/// What `task` lacks to run first now (FR-019). **Blocking.**
pub fn first_room(
    task: &str,
    loaded: &Loaded,
    sessions: &Sessions,
) -> Result<FirstRoom, CoordinatorCallError> {
    let t = loaded.task(task);
    let t = t.ok_or_else(|| refusal("not_found", "no such task"))?;
    if !t.is_open() {
        return Err(refusal("task_finished", "the task has ended"));
    }
    let (full, takers) = room_rows(board::first_room(&loaded.board, task), loaded, sessions);
    let after = t.task.after.as_ref().and_then(|a| loaded.task(a));
    let item = loaded.board.item(task);
    let waits = item.is_some_and(|i| !board::ready(&loaded.board, i));
    let after = after.filter(|_| waits);
    Ok(FirstRoom {
        task: task.to_owned(),
        full,
        takers,
        after: after.map(|a| TaskName {
            task: a.task.id.clone(),
            title: a.task.title.clone(),
            on_hold: a.on_hold(),
        }),
    })
}

impl CoordinationService {
    /// A user runs `task` before all others (`run_task_first`). Wakes the feed. **Blocking.**
    pub fn run_first_as_user(
        &self,
        by: (String, String),
        task: &str,
        hold: &[String],
    ) -> Result<(TaskRow, Option<Pointer>), CoordinatorCallError> {
        let by = OrderedBy::of_user(by);
        let first = run_first(&self.queue_env(), &by, task, hold);
        self.release_starts();
        self.changed_by_user(task, first)
    }

    /// A user takes that mark away (`clear_task_first`). Wakes the feed. **Blocking.**
    pub fn clear_first_as_user(
        &self,
        by: (String, String),
        task: &str,
    ) -> Result<(TaskRow, Option<Pointer>), CoordinatorCallError> {
        let by = OrderedBy::of_user(by);
        self.changed_by_user(task, clear_first(&self.queue_env(), &by, task))
    }

    /// What `task` lacks to run first (`get_first_room`). **Blocking.**
    pub fn first_room_view(&self, task: &str) -> Result<FirstRoom, CoordinatorCallError> {
        let (loaded, sessions) = self.board_read()?;
        first_room(task, &loaded, &sessions)
    }

    /// A user puts `task` on hold (`hold_task`); `by` is the user's id and name. Wakes the feed.
    /// **Blocking.**
    pub fn hold_as_user(
        &self,
        by: (String, String),
        task: &str,
    ) -> Result<(TaskRow, Option<Pointer>), CoordinatorCallError> {
        let by = OrderedBy::of_user(by);
        let held = hold(&self.queue_env(), &by, task);
        self.release_starts();
        self.changed_by_user(task, held)
    }

    /// The pods whose start a hold ended go now, and not with the next look at them. **Blocking.**
    pub(super) fn release_starts(&self) {
        let Some(pods) = self.worker_service() else {
            return;
        };
        let rows = self.worker_pods.list().unwrap_or_default();
        for row in rows.iter().filter(|r| r.state == WorkerState::Releasing) {
            if let Some(instance) = &row.instance {
                pods.cancel_start(instance);
            }
            pods.drive(&row.unit);
        }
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
    /// By the location that it works in, which only the daemons' snapshot knows ([`units_at`]).
    Location(&'a str),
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
        // They put waiting messages, or a new text for one, into the session (#3001).
        | RequestBody::ReleaseQueue { session, .. }
        | RequestBody::EditQueued { session, .. }
        | RequestBody::AnswerPermission { session, .. } => Some(Named::Session(session)),
        RequestBody::StartWorkerSession { unit } => Some(Named::Unit(unit)),
        // The daemon types the drafts into the session of the location, and starts it for that.
        RequestBody::SendReview { location, .. } => Some(Named::Location(location)),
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
        | RequestBody::StopTurn { .. }
        | RequestBody::StopSession { .. }
        | RequestBody::RemoveQueued { .. }
        | RequestBody::TakeQueued { .. }
        | RequestBody::ReadPermissionInput { .. }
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
        | RequestBody::RunTaskFirst { .. }
        | RequestBody::ClearTaskFirst { .. }
        | RequestBody::GetFirstRoom { .. }
        | RequestBody::RemoveTaskDependency { .. }
        | RequestBody::DecideTask { .. }
        | RequestBody::RetryMerge { .. }
        | RequestBody::GetTaskPlan { .. }
        | RequestBody::ListPrs { .. }
        | RequestBody::AnswerQuestion { .. }
        | RequestBody::AnswerWorkerProposal { .. }
        | RequestBody::WorkerSettings { .. }
        | RequestBody::RevertWorkerChange { .. }
        | RequestBody::DismissQuestion { .. }
        | RequestBody::UpdateProject { .. }
        | RequestBody::DeleteProject { .. }
        | RequestBody::SetProjectJiraToken { .. }
        | RequestBody::CreateCoordinator { .. }
        | RequestBody::SetCoordinatorProjects { .. }
        | RequestBody::SetCoordinatorChoices { .. }
        | RequestBody::SetDefaultModel { .. }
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

/// The units of `units` that work in `location`, by their session or, without one, by their branch.
pub fn units_at<'u>(
    snapshot: &'u Snapshot,
    units: &'u [StoredUnit],
    location: &'u str,
) -> impl Iterator<Item = &'u StoredUnit> {
    units.iter().filter(move |unit| {
        let session = unit.session_id.as_deref();
        let row = session.and_then(|id| snapshot.sessions.iter().find(|s| s.id == id));
        location_of(snapshot, unit, row).is_some_and(|l| l.id == location)
    })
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
