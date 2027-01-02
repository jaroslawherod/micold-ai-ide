//! The sessions of the board's workers (#2814 M2, plan *Parking and resuming*). An item that needs no
//! worker, as in CI, has none running: its session is stopped and its unit parked, with the
//! conversation and the workspace kept (FR-030, FR-031). An item that comes back has the same
//! conversation resumed, or a new session in the same workspace when that fails three times (FR-032).
//! Each [`run`] compares what the board wants with what the daemons show, so a crash between two
//! steps is made good by the next run.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use micold_core::coordination::board::{host_order, BlockCause, Ending, ItemState, Phase};
use micold_core::coordination::coordinator::SessionPicks;
use micold_core::coordination::message::{MessageKind, MessageState, StatePatch, StoredMessage};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{WorkerRecord, WorkerState};
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::messages::{
    DaemonStatus, ErrorCode, Location, LocationStatus, NewSessionKind, ProcessState, Session,
    SessionKind, SessionState, Snapshot,
};
use micold_core::platform::protocol::messages::{
    CoordinatorCallError, OperationResult, TaskFlowRef,
};
use micold_core::sessions::structured::model::ModelChoice;
use micold_core::workspaces::project::CoordinatorAreaTag;

use super::beside_store::Beside;
use super::board::{
    advance, change, change_beside, tell_resumed, tell_unblocked, Projects, Unmarked,
};
use super::daemons::BoardHost;
use super::holds::HoldNote;
use super::merge_gate::carried_out;
use super::messages::{unread_pointer, Pointer};
use super::queue::{had_earlier, internal, QueueEnv};
use super::worker_pods_store::PodWrite;
use crate::coordination::board_store::Loaded;
use crate::coordination::queue_store::StoredTask;
use crate::coordination::task_flows_store::HandedFlow;
use crate::fleet::directory::{ApiError, CreateOptions};
use crate::fleet::link_start::{root_name, unit_key, WorkspaceAsk};

/// How long a claimed resume may take, in seconds: then it counts as failed.
pub(super) const RESUME_SECS: i64 = 60;
/// The failed resumes after which the session is replaced.
pub(super) const RESUME_TRIES: u32 = 3;
/// How many more failed claims a create whose answer was lost waits for its session to be listed,
/// before another is made.
pub(super) const LISTED_TRIES: u32 = 3;
/// How long a stop may take to show, in seconds: then the session is taken as running.
pub(super) const STOP_SECS: i64 = 30;

/// How long the session of a unit that was needed no more while it started may still come up, in seconds: it
/// is stopped then (#3060 FR-030).
pub(super) const LATE_SECS: i64 = 5 * 60;

/// What the last look at the sessions saw: a session is parked or back, and a workspace lost, only
/// when two looks agree. A CLI that fails a second into its start is seen up at most once.
#[derive(Debug, Default)]
pub struct Looks {
    idle: Mutex<BTreeSet<String>>,
    up: Mutex<BTreeSet<String>>,
    lost: Mutex<BTreeSet<String>>,
    /// The sessions of the tasks on hold that were seen without a process (#2956).
    held: Mutex<BTreeSet<String>>,
    /// The units that were dead and whose session was seen live (#2904).
    back: Mutex<BTreeSet<String>>,
    /// The session of a unit that a person runs (#3060) and that is seen down: when they started it, and
    /// since when it is down.
    left: Mutex<BTreeMap<String, (i64, i64)>>,
}

/// What this look saw, for the next one.
#[derive(Default)]
struct Now {
    idle: BTreeSet<String>,
    up: BTreeSet<String>,
    lost: BTreeSet<String>,
    held: BTreeSet<String>,
    back: BTreeSet<String>,
}

/// Whether `id` was in `last` too; `now` keeps it for the next look.
fn twice(last: &Mutex<BTreeSet<String>>, now: &mut BTreeSet<String>, id: &str) -> bool {
    now.insert(id.to_owned());
    let last = last.lock().unwrap_or_else(PoisonError::into_inner);
    last.contains(id)
}

fn keep(last: &Mutex<BTreeSet<String>>, now: BTreeSet<String>) {
    *last.lock().unwrap_or_else(PoisonError::into_inner) = now;
}

/// What [`run`] works over.
pub struct SessionsEnv<'a> {
    /// The board.
    pub queue: QueueEnv<'a>,
    /// The daemons.
    pub directory: &'a dyn BoardHost,
    /// Runs the directory's calls.
    pub handle: &'a tokio::runtime::Handle,
    /// The last look.
    pub looks: &'a Looks,
    /// Whether a daemon has room for one more session.
    pub room: &'a dyn Fn(&str) -> bool,
    /// The model a new worker of a coordinator takes when nothing names one (#2992).
    pub worker_model: &'a dyn Fn(&str) -> ModelChoice,
    /// The flow that a task's worker runs by (#3060); none for a task without one.
    pub flow_of: &'a dyn Fn(&str) -> Result<Option<HandedFlow>, StoreError>,
    /// Told of a unit whose session was found live again: its restarts count anew.
    pub came_up: &'a dyn Fn(&str),
}

/// The units whose item still needs them, dead or not: one of these that exits is stopped, whatever its worker
/// reported before the item came back. **Blocking.**
pub fn needed_units(env: &QueueEnv<'_>) -> Result<BTreeSet<String>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let needed = board
        .tasks
        .iter()
        .filter(|t| board.needs_worker(&t.task.id));
    Ok(needed.filter_map(|t| t.unit.clone()).collect())
}

/// An item with the worker it has.
pub(super) struct Held<'a> {
    pub(super) task: &'a StoredTask,
    pub(super) unit: &'a StoredUnit,
    pub(super) session: &'a str,
    pub(super) wants: bool,
    /// It has an answer to read, and nothing else to do (#2899).
    pub(super) owes: bool,
    /// The pod of its own that its worker has.
    pub(super) pod: Option<&'a WorkerRecord>,
}

/// The items whose worker the board looks after: the open ones, but for those in HANDOFF, whose worker
/// [`super::hand_offs`] brings back and prompts (#3159).
fn worked(t: &&StoredTask) -> bool {
    t.is_open() && !t.place_in(Phase::Handoff)
}

/// The open items whose worker failed or was stopped, with its unit and session.
fn ended<'a>(
    board: &'a Loaded,
    units: &'a [StoredUnit],
) -> Vec<(&'a StoredTask, &'a StoredUnit, &'a str)> {
    let open = board.tasks.iter().filter(worked);
    open.filter_map(|task| {
        let id = task.unit.as_deref()?;
        let unit = units.iter().find(|u| u.record.id.as_str() == id)?;
        let over = matches!(unit.record.state, UnitState::Failed | UnitState::Stopped);
        over.then_some((task, unit, unit.session_id.as_deref()?))
    })
    .collect()
}

fn held<'a>(board: &'a Loaded, units: &'a [StoredUnit], rows: &'a [WorkerRecord]) -> Vec<Held<'a>> {
    board
        .tasks
        .iter()
        .filter(worked)
        .filter_map(|task| {
            let id = task.unit.as_deref()?;
            let unit = units.iter().find(|u| u.record.id.as_str() == id)?;
            let row = rows.iter().find(|row| row.unit == id);
            (unit.record.state == UnitState::Running).then_some(Held {
                task,
                unit,
                session: unit.session_id.as_deref()?,
                wants: board.wants_session(&task.task.id),
                owes: false,
                pod: row,
            })
        })
        .collect()
}

/// Whether the parked worker of `h` has an answer to read (#2899): it is resumed for that turn and
/// parked again once idle. One that came after the park counts, and one from before it that no resume
/// was for (#3552). [`shown`] marks the latter, so an answer that is not acknowledged resumes nothing
/// again.
fn owes_answer(
    env: &QueueEnv<'_>,
    board: &Loaded,
    h: &Held<'_>,
) -> Result<bool, CoordinatorCallError> {
    let Some(parked_at) = h.unit.parking.at else {
        return Ok(false);
    };
    if !board.answer_resumes(&h.task.task.id) {
        return Ok(false);
    }
    let all = env
        .messages
        .list(&h.task.task.coordinator)
        .map_err(internal)?;
    let owed = unread_answers(&all, h.session)
        .any(|(m, s)| m.created_at >= parked_at || s.listed_at.is_none());
    Ok(owed)
}

/// The answers, and the user's feedback, that `session` did not acknowledge.
fn unread_answers<'a>(
    all: &'a [(StoredMessage, MessageState)],
    session: &'a str,
) -> impl Iterator<Item = &'a (StoredMessage, MessageState)> {
    all.iter().filter(move |(m, s)| {
        let feedback = m.message.kind == MessageKind::Event
            && m.message.event_type.as_deref() == Some(super::board::FEEDBACK_EVENT);
        (m.message.kind == MessageKind::Answer || feedback)
            && m.message.to_session.as_deref() == Some(session)
            && s.acked_at.is_none()
    })
}

/// Marks what the resumed worker of `session` was told to read.
fn shown(env: &QueueEnv<'_>, coordinator: &str, session: &str) -> Result<(), CoordinatorCallError> {
    let all = env.messages.list(coordinator).map_err(internal)?;
    let told: Vec<String> = unread_answers(&all, session)
        .map(|(m, _)| m.id.clone())
        .collect();
    let patch = StatePatch {
        listed_at: Some(env.now),
        ..Default::default()
    };
    env.messages.mark(&told, &patch).map_err(internal)
}

/// Asks for the pod of the worker of `row`, which has an answer to read (#2899) and has none (#2968): its
/// item holds no slot for that turn, so its driver takes the place, as for a session that a user starts.
fn pod_for_answer(env: &QueueEnv<'_>, row: &WorkerRecord) -> Result<(), CoordinatorCallError> {
    if row.pod != PodAt::Away || row.wanted_since.is_some() {
        return Ok(());
    }
    // A row that changed meanwhile is for the next look.
    asks_for_pod(env, row)?;
    Ok(())
}

/// Asks the driver of `row`'s worker to bring its pod back, with three new attempts. Not when the row changed
/// meanwhile.
pub(super) fn asks_for_pod(
    env: &QueueEnv<'_>,
    row: &WorkerRecord,
) -> Result<bool, CoordinatorCallError> {
    let beside = Beside {
        pods: vec![PodWrite::put(row, row.wanted_by_hand(env.now))],
        ..Beside::default()
    };
    let asked = change_beside(env, &Projects::default(), None, &beside, None, |_| ())?;
    Ok(asked.is_some())
}

/// Whether the worker of a finished item is still to be stopped: not parked yet, or parked with the
/// stop not seen to be made (#2886). A session that a person runs there is theirs to end (#3060 FR-035).
fn to_stop(unit: &StoredUnit) -> bool {
    unit.person_since.is_none() && (!unit.is_parked() || unit.parking.stop_due)
}

/// Lets go of the units whose session a person had (#3060 FR-035) and that ended: seen down for as long as
/// a start may take, or with nothing left that could start it.
fn persons_left(
    env: &SessionsEnv<'_>,
    persons: &[&StoredUnit],
    rows: &[WorkerRecord],
    snapshot: &Snapshot,
) -> Result<(), CoordinatorCallError> {
    let now = env.queue.now;
    let mut down = env
        .looks
        .left
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    down.retain(|id, _| persons.iter().any(|u| u.record.id.as_str() == id));
    for unit in persons {
        let id = unit.record.id.as_str();
        let session = unit.session_id.as_deref();
        let shown = snapshot
            .sessions
            .iter()
            .find(|s| Some(s.id.as_str()) == session);
        let row = rows.iter().find(|row| row.unit == id);
        let comes_back = row.is_some_and(|row| row.wanted_since.is_some());
        let is_over = match (seen(snapshot, unit, shown), row) {
            _ if comes_back => false,
            (Seen::Down, _) => true,
            // Its pod was given back, or it is gone with its daemon.
            (Seen::Unknown, Some(row)) => row.is_without_pod(),
            (Seen::Unknown, None) => !snapshot.daemons.iter().any(|d| d.id == unit.daemon),
            (Seen::Live { .. } | Seen::Starting, _) => false,
        };
        let Some(since) = unit.person_since.filter(|_| is_over) else {
            down.remove(id);
            continue;
        };
        let seen = down.entry(id.to_owned()).or_insert((since, now));
        if seen.0 != since {
            // It was started anew.
            *seen = (since, now);
        }
        if now - seen.1 >= RESUME_SECS {
            let left = env.queue.queue.person_left(&unit.record.id, since);
            left.map_err(internal)?;
            down.remove(id);
            tracing::info!(unit = id, "board: the session a person started is over");
        }
    }
    Ok(())
}

/// The units whose worker is needed no more and was not stopped yet: those of the items that are
/// DONE and handed off, and of every item that ended once its coordinator, or the runtime, closed the unit.
fn unclosed<'a>(
    board: &'a Loaded,
    units: &'a [StoredUnit],
) -> impl Iterator<Item = &'a StoredUnit> {
    let over = board.tasks.iter().filter(|t| !t.is_open());
    over.filter_map(|t| {
        let id = t.unit.as_deref()?;
        let unit = units.iter().find(|u| u.record.id.as_str() == id)?;
        let stops = match unit.record.state {
            UnitState::Done => true,
            UnitState::Running => {
                t.place == ItemState::Ended(Ending::Done) && !board.hands_off(&t.task.id)
            }
            UnitState::Failed | UnitState::Stopped => false,
        };
        (stops && to_stop(unit)).then_some(unit)
    })
}

/// Where the snapshot shows a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seen {
    /// Its process runs; `idle` when it is in no turn.
    Live { idle: bool },
    /// Its process is not up yet, or starts again after it died.
    Starting,
    /// Its process does not run, or the daemon does not know it.
    Down,
    /// Its daemon does not answer.
    Unknown,
}

pub(super) fn seen(snapshot: &Snapshot, unit: &StoredUnit, session: Option<&Session>) -> Seen {
    let online = |d: &micold_core::platform::client_api::messages::Daemon| {
        d.id == unit.daemon && d.status == DaemonStatus::Online
    };
    // An online daemon without a project has not listed any yet.
    let listed =
        |p: &micold_core::platform::client_api::messages::Project| p.daemon_id == unit.daemon;
    if !snapshot.daemons.iter().any(online) || !snapshot.projects.iter().any(listed) {
        return Seen::Unknown;
    }
    session.map_or(Seen::Down, state_of)
}

/// How `session`, of a daemon that answers, is.
pub(super) fn state_of(session: &Session) -> Seen {
    if !session.reachable {
        return Seen::Unknown;
    }
    match session.state {
        SessionState::Stopped | SessionState::Error => Seen::Down,
        _ if session.process == ProcessState::Starting => Seen::Starting,
        _ if session.process == ProcessState::Down => Seen::Down,
        // A session that waits is at its prompt: the item needs no answer of it any more.
        SessionState::Working => Seen::Live { idle: false },
        SessionState::Waiting | SessionState::Idle => Seen::Live {
            idle: !session.agents.iter().any(|a| a.running),
        },
    }
}

/// The location `unit` works in: its session's, or the one of its branch when the daemon does not
/// know the session any more.
pub(super) fn location_of<'s>(
    snapshot: &'s Snapshot,
    unit: &StoredUnit,
    session: Option<&Session>,
) -> Option<&'s Location> {
    if let Some(session) = session {
        return snapshot
            .locations
            .iter()
            .find(|l| l.id == session.location_id);
    }
    let project = snapshot
        .projects
        .iter()
        .find(|p| p.daemon_id == unit.daemon && p.identity == unit.record.project)?;
    snapshot
        .locations
        .iter()
        .find(|l| l.project_id == project.id && l.branch == unit.record.worktree)
}

/// Whether the workspace of `unit` is gone from its daemon, which answers.
pub(super) fn workspace_is_lost(
    snapshot: &Snapshot,
    unit: &StoredUnit,
    session: Option<&Session>,
) -> bool {
    let at = location_of(snapshot, unit, session);
    match at {
        Some(location) => location.status == LocationStatus::Missing,
        // A live unit whose session went is `gone_sessions`' to settle.
        None => session.is_none() && unit.is_parked(),
    }
}

/// Parks, resumes and replaces the sessions of the board's workers, takes back the workers a user
/// started again, and marks the items whose workspace is gone. The pointers to type, and whether a session was to change, which the board may
/// show. **Blocking.**
pub fn run(env: &SessionsEnv<'_>) -> Result<(Vec<Pointer>, bool), CoordinatorCallError> {
    let queue = &env.queue;
    let mut pointers = Vec::new();
    let units = queue.units.units().map_err(internal)?;
    let board = queue.queue.board(&units).map_err(internal)?;
    for (coordinator, session) in queue.queue.forward_messages().map_err(internal)? {
        let parked = |u: &StoredUnit| u.session_id.as_deref() == Some(&*session) && u.is_parked();
        if !units.iter().any(parked) {
            pointers.extend(unread_pointer(
                &queue.message_env(),
                &coordinator,
                &session,
            )?);
        }
    }
    let rows = queue.queue.worker_rows().map_err(internal)?;
    let mut held = held(&board, &units, &rows);
    for h in &mut held {
        h.owes = owes_answer(queue, &board, h)?;
        h.wants = h.wants || h.owes;
    }
    let mut ended = ended(&board, &units);
    // A worker lost with its pod is stopped, so it is not among the held: its mark stays until its
    // session is there again (#2915 FR-024).
    let marked = |task: &StoredTask| task.blocks().contains(&BlockCause::WorkspaceLost);
    let gone: Vec<(&StoredUnit, &str)> = ended
        .iter()
        .filter(|(task, _, _)| marked(task))
        .map(|&(_, unit, session)| (unit, session))
        .collect();
    // The worktree of one whose pod is on its way out was deleted: its session may run in a kept pod
    // to save the work, and the worker stays stopped (#2915 FR-033).
    ended.retain(|(_, unit, _)| {
        let mut over = rows
            .iter()
            .filter(|row| row.over.is_some() || row.state == WorkerState::Releasing);
        !over.any(|row| row.unit == unit.record.id.as_str())
    });
    // A task on hold keeps its session stopped, whoever starts it, and one that waits to go on is brought
    // back by its turn (#2956).
    let (on_hold, mut ended): (Vec<_>, Vec<_>) =
        ended.into_iter().partition(|(task, ..)| task.on_hold());
    ended.retain(|(task, ..)| task.waits_since().is_none());
    // An item that was decided at once, or merged on GitHub, ended before its worker was parked. One
    // sent back to TODO is open, and only its decision names the unit it had. Many are in both.
    let decided = carried_out(&board, &units)
        .into_iter()
        .filter_map(|over| over.unit)
        .filter(|u| u.record.state == UnitState::Done && to_stop(u));
    // One that a worker found not ready is open too, and has no decision (#3060 FR-013).
    let earlier = units
        .iter()
        .filter(|u| u.record.state == UnitState::Done && to_stop(u))
        .filter(|u| board.tasks.iter().any(|t| had_earlier(t, u)));
    // The driver of a worker's pod ends its session, after its last turn and before its check (#2915).
    let in_pods: BTreeSet<&str> = rows.iter().map(|row| row.unit.as_str()).collect();
    let closed: BTreeMap<&str, &StoredUnit> = decided
        .chain(unclosed(&board, &units))
        .chain(earlier)
        .filter(|u| !in_pods.contains(u.record.id.as_str()))
        .map(|u| (u.record.id.as_str(), u))
        .collect();
    // The daemons are asked only when a session is to change, and now and then for a workspace that
    // went, a parked session somebody started and the worker of an item that is over.
    let running = held.iter().filter(|h| h.task.on_hold());
    let stops: Vec<Stopping<'_>> = running
        .map(|h| (h.task, h.unit, h.session))
        .chain(on_hold)
        .collect();
    let unstopped = {
        let down = env
            .looks
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        stops.iter().any(|(.., session)| !down.contains(*session))
    };
    let due = unstopped
        || held.iter().any(|h| {
            let parking = h.unit.parking;
            let unread = h.wants && parking.brief_due;
            h.wants == h.unit.is_parked() || (h.wants && parking.go_on_due) || unread
        });
    let persons: Vec<&StoredUnit> = units.iter().filter(|u| u.person_since.is_some()).collect();
    let none = held.is_empty() && ended.is_empty() && closed.is_empty() && stops.is_empty();
    let none = none && persons.is_empty();
    if none || !(due || queue.now % 10 < 2) {
        return Ok((pointers, false));
    }
    let snapshot = env.handle.block_on(env.directory.list());
    persons_left(env, &persons, &rows, &snapshot)?;
    let (mut now, mut lost) = (Now::default(), BTreeSet::new());
    let (told, mut again, unmarked) = started_again(env, &board, &ended, &snapshot, &mut now)?;
    pointers.extend(told);
    let gone: BTreeSet<String> = gone
        .into_iter()
        .filter(|(unit, session)| {
            let row = snapshot.sessions.iter().find(|s| s.id == *session);
            !matches!(seen(&snapshot, unit, row), Seen::Live { .. })
        })
        .map(|(unit, _)| unit.record.id.as_str().to_owned())
        .collect();
    let mut live = BTreeSet::new();
    for stop in stops {
        let row = rows.iter().find(|r| r.unit == stop.1.record.id.as_str());
        let gone = row.is_some_and(WorkerRecord::is_without_pod);
        if !stop_held(env, stop, gone, &snapshot, &mut now)? {
            live.insert(stop.0.task.id.clone());
        }
    }
    let still = queue.queue.set_unstopped(live);
    for h in in_order(&board, &held) {
        let session = snapshot.sessions.iter().find(|s| s.id == h.session);
        let at = seen(&snapshot, h.unit, session);
        let id = h.unit.record.id.as_str();
        let marked = h.task.blocks().contains(&BlockCause::WorkspaceLost);
        // One without a pod is its driver's until that is back, whatever is still listed of it (#2968).
        if at == Seen::Unknown || h.pod.is_some_and(WorkerRecord::is_without_pod) {
            // Nothing is known of it: its mark stays.
            if marked {
                lost.insert(id.to_owned());
            }
            if let Some(row) = h.pod.filter(|_| h.owes) {
                pod_for_answer(queue, row)?;
            }
            continue;
        }
        if workspace_is_lost(&snapshot, h.unit, session) {
            // A mark needs no second look: this process may have started after it was set.
            if twice(&env.looks.lost, &mut now.lost, id) || marked {
                lost.insert(id.to_owned());
            }
            continue;
        }
        if h.task.dead_since.is_some() {
            // Of a parked one only its daemon and its workspace have to be there.
            let live = matches!(at, Seen::Live { .. });
            if h.unit.is_parked() || (live && twice(&env.looks.back, &mut now.back, id)) {
                again.insert(id.to_owned());
            }
        }
        // One that waits for its slot is told once it has it, and a parked one as it is brought back.
        let waits = h.task.waits_since().is_some() || h.task.released();
        if h.unit.parking.go_on_due && !waits {
            if !h.wants {
                env.queue
                    .queue
                    .set_go_on_due(&h.unit.record.id, false)
                    .map_err(internal)?;
            } else if matches!(at, Seen::Live { .. })
                && !h.unit.is_parked()
                && !h.unit.parking.brief_due
            {
                send_go_on(env, h.task, h.unit, h.session)?;
            }
        }
        if h.task.on_hold() {
            // Stopped above, whatever its turn does.
        } else if h.unit.parking.brief_due && !h.unit.is_parked() && h.wants {
            // It has room, and was not stopped since its hold: the next look types its brief.
            queue
                .queue
                .park_unit(&h.unit.record.id, queue.now)
                .map_err(internal)?;
        } else if h.unit.parking.brief_due && h.task.waits_since().is_some() {
            stop_unbriefed(env, h, at)?;
        } else if h.wants {
            if h.unit.is_parked() {
                bring_back(env, &board, h, &snapshot, session, at, &mut now)?;
            } else if matches!(at, Seen::Live { .. }) {
                // It went on before it was stopped.
                pointers.extend(tell_resumed(queue, &board, h.task, h.session)?);
            }
        } else if h.task.released() && (at != Seen::Down || board.needs_worker(&h.task.task.id)) {
            // This look may give it its slot again (#2904 FR-012). One that is down and not needed is
            // parked, which counts as its return.
        } else {
            leave(env, &units, h, session, at, &mut now)?;
        }
    }
    for unit in closed.into_values() {
        stop_closed(env, unit, &snapshot, &mut now)?;
    }
    keep(&env.looks.idle, now.idle);
    keep(&env.looks.up, now.up);
    keep(&env.looks.lost, now.lost);
    keep(&env.looks.held, now.held);
    keep(&env.looks.back, now.back);
    let mut marked: BTreeSet<String> = held
        .iter()
        .filter(|h| marked(h.task))
        .map(|h| h.unit.record.id.as_str().to_owned())
        .collect();
    marked.extend(gone.iter().cloned());
    lost.extend(gone);
    let changed = due || still || !again.is_empty() || marked != lost;
    if !again.is_empty() || marked != lost {
        let projects = Projects {
            lost: Some(lost),
            back: Some(again),
            ..Projects::default()
        };
        pointers.extend(advance(queue, &projects)?);
    }
    if !unmarked.is_empty() {
        let units = queue.units.units().map_err(internal)?;
        let board = queue.queue.board(&units).map_err(internal)?;
        for mark in &unmarked {
            pointers.extend(tell_unblocked(queue, &board, mark)?);
        }
    }
    Ok((pointers, changed))
}

/// A task on hold with its unit and session.
type Stopping<'a> = (&'a StoredTask, &'a StoredUnit, &'a str);

/// Stops the session of a task on hold, in the middle of its turn too (#2956 research R6). Whether it is
/// seen to be over. A running unit is parked first, so the exit counts as none; one that failed or was
/// stopped keeps its state. A stop that does not show is asked for again by the next look. With its pod
/// `gone` nothing of it runs any more (#2968).
fn stop_held(
    env: &SessionsEnv<'_>,
    (task, unit, session): Stopping<'_>,
    gone: bool,
    snapshot: &Snapshot,
    now: &mut Now,
) -> Result<bool, CoordinatorCallError> {
    let queue = &env.queue;
    let row = snapshot.sessions.iter().find(|s| s.id == session);
    let at = if gone {
        Seen::Down
    } else {
        seen(snapshot, unit, row)
    };
    if at == Seen::Unknown {
        // Of a worker that went with its pod nothing is left to stop (#2915 FR-024).
        let gone = unit.record.state != UnitState::Running
            && task.blocks().contains(&BlockCause::WorkspaceLost);
        if gone {
            now.held.insert(session.to_owned());
        }
        return Ok(gone);
    }
    let (id, runs) = (task.task.id.as_str(), at != Seen::Down);
    if unit.record.state == UnitState::Running && !unit.is_parked() {
        let cut_off = runs && at != Seen::Live { idle: true };
        let parked = queue
            .queue
            .park_held(id, &unit.record.id, cut_off, queue.now)
            .map_err(internal)?;
        if !parked {
            // It was resumed meanwhile.
            return Ok(false);
        }
        tracing::info!(task = id, cut_off, "board: worker of a task on hold parked");
    }
    if !runs {
        queue
            .queue
            .clear_stop_due(&unit.record.id)
            .map_err(internal)?;
        now.held.insert(session.to_owned());
        return Ok(true);
    }
    let stopped = env.directory.stop_session(&unit.daemon, session);
    match env.handle.block_on(stopped) {
        Ok(()) => {
            queue
                .queue
                .clear_stop_due(&unit.record.id)
                .map_err(internal)?;
        }
        Err(error) => {
            tracing::warn!(task = id, error = %error.message, "board: the session of a task on hold was not stopped");
        }
    }
    Ok(false)
}

/// Stops the worker of a task that was resumed before its worker was there, and waits for room: it runs
/// without a slot, and has not got its brief (#2956 FR-005, FR-031).
fn stop_unbriefed(
    env: &SessionsEnv<'_>,
    h: &Held<'_>,
    at: Seen,
) -> Result<(), CoordinatorCallError> {
    let (queue, id) = (&env.queue, &h.unit.record.id);
    let parked = h.unit.is_parked() || queue.queue.park_unit(id, queue.now).map_err(internal)?;
    if !parked {
        return Ok(());
    }
    if at == Seen::Down {
        queue.queue.clear_stop_due(id).map_err(internal)?;
        return Ok(());
    }
    let stopped = env.directory.stop_session(&h.unit.daemon, h.session);
    match env.handle.block_on(stopped) {
        Ok(()) => {
            queue.queue.clear_stop_due(id).map_err(internal)?;
        }
        Err(error) => {
            tracing::warn!(unit = id.as_str(), error = %error.message, "board: the session of a task that waits for room was not stopped");
        }
    }
    Ok(())
}

/// The workers, those that wait with their slot for room on their machine in the order in which they
/// get it; one whose place a first task keeps is left out (#2956 FR-013).
fn in_order<'a, 'b>(board: &Loaded, held: &'a [Held<'b>]) -> Vec<&'a Held<'b>> {
    if board.board.rooms.is_none() {
        return held.iter().collect();
    }
    let order = host_order(&board.board);
    let place = |h: &&Held<'_>| {
        let waits = order.iter().position(|(id, _)| *id == h.task.task.id);
        waits.filter(|_| h.task.machine_wait)
    };
    let mut list: Vec<&Held<'_>> = held
        .iter()
        .filter(|h| place(h).is_none_or(|at| order[at].1))
        .collect();
    list.sort_by_key(place);
    list
}

/// What to type, the units taken back, and the marks that go with them.
type StartedAgain = (Vec<Pointer>, BTreeSet<String>, Vec<Unmarked>);

/// The failed and stopped workers whose session a user started again go on: their unit runs, so the
/// mark of their item goes with its cause (FR-036). What to type to each whose item needs it; the
/// others are parked by a later look.
fn started_again(
    env: &SessionsEnv<'_>,
    board: &Loaded,
    ended: &[(&StoredTask, &StoredUnit, &str)],
    snapshot: &Snapshot,
    now: &mut Now,
) -> Result<StartedAgain, CoordinatorCallError> {
    let (mut pointers, mut again, mut unmarked) = (Vec::new(), BTreeSet::new(), Vec::new());
    for &(task, unit, session) in ended {
        let row = snapshot.sessions.iter().find(|s| s.id == session);
        let was_down = match seen(snapshot, unit, row) {
            at @ (Seen::Down | Seen::Starting) => {
                // Only a failed one is asked for it below; another process shows its restart (#2904).
                if at == Seen::Starting && unit.record.state != UnitState::Failed {
                    continue;
                }
                // Stored: a restart of this process must not forget it (#2885).
                env.queue
                    .queue
                    .set_seen_down(&unit.record.id, true)
                    .map_err(internal)?;
                continue;
            }
            Seen::Unknown => continue,
            // Only an exit makes a worker `stopped`.
            Seen::Live { .. } => unit.record.state == UnitState::Stopped || unit.parking.seen_down,
        };
        if !was_down || !twice(&env.looks.up, &mut now.up, session) {
            continue;
        }
        let id = &unit.record.id;
        if let Err(error) = env.queue.units.set_state(id, UnitState::Running) {
            tracing::warn!(unit = id.as_str(), %error, "board: a worker is live again and not taken");
            continue;
        }
        env.queue.queue.set_seen_down(id, false).map_err(internal)?;
        env.queue.queue.unpark_unit(id).map_err(internal)?;
        (env.came_up)(id.as_str());
        again.insert(id.as_str().to_owned());
        let marks = task
            .blocks()
            .into_iter()
            .filter(|cause| matches!(cause, BlockCause::WorkerFailed | BlockCause::WorkerStopped));
        unmarked.extend(marks.map(|cause| Unmarked {
            task: task.task.id.clone(),
            cause,
            since: board.blocked_since(&task.task.id, cause),
        }));
        tracing::info!(
            task = task.task.id,
            unit = id.as_str(),
            "board: worker started again"
        );
        if board.wants_session_again(&task.task.id) {
            let unread = unread_pointer(&env.queue.message_env(), &task.task.coordinator, session)?;
            match unread {
                Some(pointer) => pointers.push(pointer),
                None => {
                    // Stored first: a send that fails is made again by a later look (#2884).
                    env.queue.queue.set_go_on_due(id, true).map_err(internal)?;
                    send_go_on(env, task, unit, session)?;
                }
            }
        }
    }
    Ok((pointers, again, unmarked))
}

/// The item needs no session: a live one is parked once two looks found it in no turn, and one that
/// ended by itself is parked where it is.
fn leave(
    env: &SessionsEnv<'_>,
    units: &[StoredUnit],
    h: &Held<'_>,
    session: Option<&Session>,
    at: Seen,
    now: &mut Now,
) -> Result<(), CoordinatorCallError> {
    let queue = &env.queue;
    let (task, unit) = (h.task.task.id.as_str(), &h.unit.record.id);
    if h.task.machine_wait {
        queue
            .queue
            .set_machine_wait(task, false)
            .map_err(internal)?;
    }
    // The session that a user started for a parked worker ends with its pod, after a while without a turn
    // (#2968 FR-010).
    let by_hand = h.unit.is_parked() && h.pod.is_some_and(|row| row.by_hand);
    let stop = match at {
        Seen::Live { idle: true } if by_hand => return Ok(()),
        Seen::Live { idle: true } => twice(&env.looks.idle, &mut now.idle, h.session),
        Seen::Down => false,
        Seen::Live { idle: false } | Seen::Starting | Seen::Unknown => return Ok(()),
    };
    // The stop was made, and the process ended before it noted that: one started later is not it (#3011).
    if at == Seen::Down && h.unit.parking.stop_due {
        queue.queue.clear_stop_due(unit).map_err(internal)?;
    }
    // One that gave its slot up gets it back only as one that is parked, also when its daemon came
    // back without the session (#2904).
    let known = session.is_some() || h.task.released();
    let ended = at == Seen::Down && known && !h.unit.is_parked();
    if !(stop || ended)
        || !queue
            .queue
            .park(units, task, unit, queue.now)
            .map_err(internal)?
    {
        return Ok(());
    }
    if !stop {
        // It ended by itself: there is nothing to stop.
        queue.queue.clear_stop_due(unit).map_err(internal)?;
        return Ok(());
    }
    tracing::info!(task, unit = unit.as_str(), "board: worker parked");
    let stopped = env.directory.stop_session(&h.unit.daemon, h.session);
    match env.handle.block_on(stopped) {
        Ok(()) => {
            queue.queue.clear_stop_due(unit).map_err(internal)?;
        }
        // It still shows as live, so a later look stops it.
        Err(error) => {
            tracing::warn!(task, error = %error.message, "board: a parked session was not stopped");
        }
    }
    Ok(())
}

/// The session of a unit whose item is over is stopped once its turn is over (FR-030): it would
/// hold a slot of its daemon for ever. The unit is parked first, so the exit counts as none; that also
/// notes the stop, so a session a user starts again runs on. A stop that fails takes the note back,
/// and a later look makes it again. One this process did not get to make stays due (#2886).
fn stop_closed(
    env: &SessionsEnv<'_>,
    unit: &StoredUnit,
    snapshot: &Snapshot,
    now: &mut Now,
) -> Result<(), CoordinatorCallError> {
    let queue = &env.queue;
    let id = &unit.record.id;
    let mut stop = None;
    if let Some(session) = unit.session_id.as_deref() {
        let row = snapshot.sessions.iter().find(|s| s.id == session);
        match seen(snapshot, unit, row) {
            Seen::Live { idle: true } if twice(&env.looks.idle, &mut now.idle, session) => {
                stop = Some(session);
            }
            // `SqlQueueStore::stop_later`: it was starting when it was needed no more.
            Seen::Down if unit.parking.stop_due && started(unit, queue.now) => return Ok(()),
            Seen::Down => {}
            Seen::Live { .. } | Seen::Starting | Seen::Unknown => return Ok(()),
        }
    }
    // A unit that is not closed yet is parked like any other: its coordinator still closes it. One
    // that was closed or parked meanwhile is for the next look.
    if !unit.is_parked()
        && !queue
            .queue
            .park_over(id, stop.is_some(), queue.now)
            .map_err(internal)?
    {
        return Ok(());
    }
    let Some(session) = stop else {
        queue.queue.clear_stop_due(id).map_err(internal)?;
        return Ok(());
    };
    let stopped = env.directory.stop_session(&unit.daemon, session);
    if let Err(error) = env.handle.block_on(stopped) {
        tracing::warn!(unit = id.as_str(), error = %error.message, "board: the session of an item that is over was not stopped");
        queue.queue.unpark_unit(id).map_err(internal)?;
        return Ok(());
    }
    queue.queue.clear_stop_due(id).map_err(internal)?;
    tracing::info!(
        unit = id.as_str(),
        "board: worker of an item that is over stopped"
    );
    Ok(())
}

/// Whether a start of the session of `unit` was asked for so lately that it may still come up.
fn started(unit: &StoredUnit, now: i64) -> bool {
    let claimed = unit.parking.resume_started_at;
    claimed.is_some_and(|at| now - at < LATE_SECS)
}

/// Tells the live worker of `unit` to go on; the stored mark that it is due goes once the send
/// succeeded, so it is delivered once, and a send that fails is made again by a later look.
fn send_go_on(
    env: &SessionsEnv<'_>,
    task: &StoredTask,
    unit: &StoredUnit,
    session: &str,
) -> Result<(), CoordinatorCallError> {
    let text = go_on(task);
    let sent = env.directory.send_prompt(&unit.daemon, session, &text);
    if let Err(error) = env.handle.block_on(sent) {
        tracing::warn!(task = task.task.id, error = %error.message, "board: a worker was not told to go on");
        return Ok(());
    }
    env.queue
        .queue
        .set_go_on_due(&unit.record.id, false)
        .map_err(internal)?;
    Ok(())
}

/// What a worker that is live again is told: of its messages, or to go on.
fn words(
    env: &QueueEnv<'_>,
    task: &StoredTask,
    session: &str,
) -> Result<Pointer, CoordinatorCallError> {
    let coordinator = &task.task.coordinator;
    let unread = unread_pointer(&env.message_env(), coordinator, session)?;
    Ok(unread.unwrap_or_else(|| Pointer {
        coordinator: coordinator.clone(),
        session: Some(session.to_owned()),
        text: go_on(task),
    }))
}

/// The parked worker of an item that needs it: resumed, or replaced. Once its session is live it is
/// told why, and only then it is parked no more: a send that fails is made again by the next look.
fn bring_back(
    env: &SessionsEnv<'_>,
    board: &Loaded,
    h: &Held<'_>,
    snapshot: &Snapshot,
    session: Option<&Session>,
    at: Seen,
    now: &mut Now,
) -> Result<(), CoordinatorCallError> {
    let queue = &env.queue;
    let store = queue.queue;
    let (task, unit) = (h.task.task.id.as_str(), &h.unit.record.id);
    let parking = h.unit.parking;
    let claimed = parking.resume_started_at;
    if matches!(at, Seen::Live { .. }) {
        let stopping = parking.at.is_some_and(|at| queue.now - at < STOP_SECS);
        if claimed.is_none() && stopping && !parking.brief_due {
            return Ok(());
        }
        if !twice(&env.looks.up, &mut now.up, h.session) {
            return Ok(());
        }
        tell_resumed(queue, board, h.task, h.session)?;
        let text = if parking.brief_due {
            let plan = store.plan(task).map_err(internal)?;
            first_words(h.task, plan.map(|(body, _)| body).as_deref(), board)
        } else {
            words(queue, h.task, h.session)?.text
        };
        let sent = env.directory.send_prompt(&h.unit.daemon, h.session, &text);
        if let Err(error) = env.handle.block_on(sent) {
            tracing::warn!(task, error = %error.message, "board: a worker was not told to go on");
            return Ok(());
        }
        // The words were typed, so the unit is unparked whatever comes of the event: at worst it gets
        // one more line.
        if let Err(error) = shown(queue, &h.task.task.coordinator, h.session) {
            tracing::warn!(task, error = %error.message, "board: a read answer was not marked");
        }
        if let Err(error) = super::go_on::resumed(queue, h.session) {
            tracing::warn!(task, error = %error.message, "board: a go-on event was not marked");
        }
        store.unpark_unit(unit).map_err(internal)?;
        store.set_machine_wait(task, false).map_err(internal)?;
        (env.came_up)(unit.as_str());
        tracing::info!(task, unit = unit.as_str(), "board: worker resumed");
        return Ok(());
    }
    let mut failures = parking.resume_failures;
    if let Some(claimed) = claimed {
        if queue.now - claimed < RESUME_SECS {
            return Ok(());
        }
        if !store.resume_failed(unit, claimed).map_err(internal)? {
            return Ok(());
        }
        failures += 1;
    }
    // A pod of its own is there for it alone, and has its place; what its daemon says of its room comes a
    // while after the pod is back, and giving it back meanwhile would only bring it back again (#2968).
    if h.pod.is_none() && !(env.room)(&h.unit.daemon) {
        let resumed = h.task.hold_note.as_ref().and_then(HoldNote::untold);
        if let Some(since) = resumed {
            // It gave its slot and place back with the hold, so it holds neither without the other.
            change(queue, &Projects::default(), None, |b| {
                b.waits_again(task, since)
            })?;
            return Ok(());
        }
        store.set_machine_wait(task, true).map_err(internal)?;
        return Ok(());
    }
    store.set_machine_wait(task, false).map_err(internal)?;
    if !store.claim_resume(unit, queue.now).map_err(internal)? {
        return Ok(());
    }
    if failures >= RESUME_TRIES {
        return replace(env, h, snapshot, session, at, failures);
    }
    if at == Seen::Starting {
        // Somebody or its daemon starts it.
        return Ok(());
    }
    if let Err(error) = env
        .handle
        .block_on(env.directory.restart_session(&h.unit.daemon, h.session))
    {
        tracing::warn!(task, error = %error.message, "board: a session was not resumed");
    }
    Ok(())
}

/// Starts a new session in the workspace of `h`'s unit, for the claim this run holds, and makes it
/// the unit's; its messages move to it with the store. It gets its brief when it is live.
pub(super) fn replace(
    env: &SessionsEnv<'_>,
    h: &Held<'_>,
    snapshot: &Snapshot,
    session: Option<&Session>,
    at: Seen,
    failures: u32,
) -> Result<(), CoordinatorCallError> {
    let queue = &env.queue;
    let (task, unit) = (h.task.task.id.as_str(), &h.unit.record.id);
    let Some(location) = location_of(snapshot, h.unit, session) else {
        tracing::warn!(task, "board: no workspace for a new session");
        return Ok(());
    };
    // The new session goes on by the flow of the one it replaces.
    let flow = (env.flow_of)(task).map_err(internal)?;
    let place = place_of_new(snapshot, h.unit, flow.is_some(), location);
    // A session that was made and not stored, as its answer was lost or this process ended, is the
    // one that was not there before: it is taken, and no session a user has there.
    let known = queue.queue.replace_known(unit).map_err(internal)?;
    let left = match &known {
        None => None,
        Some(known) => made(env, snapshot, h, place, known)?,
    };
    // A create that was made and not seen yet may be listed late: wait some claims for it, then
    // make another (the stored list is then taken again).
    if known.is_some() && left.is_none() && failures < RESUME_TRIES + LISTED_TRIES {
        return Ok(());
    }
    let new = match left {
        Some(session) => session,
        None => {
            // Its daemon may have lost the flow with the session.
            if let Some(flow) = &flow {
                let given = env.directory.put_task_flow(&h.unit.daemon, flow);
                if let Err(error) = env.handle.block_on(given) {
                    tracing::warn!(task, error = %error.message, "board: no new session: its flow was not taken");
                    return Ok(());
                }
            }
            let there = snapshot.sessions.iter();
            let there: Vec<String> = there
                .filter(|s| place == Some(&s.location_id))
                .map(|s| s.id.clone())
                .collect();
            let store = |known| queue.queue.set_replace_known(unit, queue.now, known);
            if !store(Some(&there)).map_err(internal)? {
                return Ok(());
            }
            let provider = crate::fleet::directory::provider_id(
                micold_core::sessions::session::AiCli::ClaudeCode,
            );
            // The new session starts on what the replaced one was on (#2811, FR-004); where that is
            // not known any more, on what its worker was started on, the project's confirmed values
            // among it (#2996 FR-020), or else on the model a new worker takes (#2992 FR-005).
            let picks = match session {
                Some(s) => SessionPicks::stored(s.model.clone(), s.effort.clone()),
                None => h
                    .pod
                    .map(|row| row.session.picks.clone())
                    .unwrap_or_else(|| SessionPicks {
                        model: (env.worker_model)(&h.task.task.coordinator),
                        ..SessionPicks::default()
                    }),
            };
            let flow = flow.map(|flow| flow.flow);
            let made = match workspace_of(h.unit, &picks, flow.as_ref()) {
                // Its daemon has to know the worktrees and their access before the first launch.
                Some(ask) => {
                    let laid_out = env.directory.provision_workspace(&h.unit.daemon, ask);
                    env.handle.block_on(laid_out).and_then(|done| match done {
                        OperationResult::WorkspaceProvisioned { session, .. } => {
                            Ok(session.to_string())
                        }
                        _ => Err(ApiError::new(ErrorCode::Internal, "no session created")),
                    })
                }
                None => env.handle.block_on(env.directory.create_session(
                    &h.unit.daemon,
                    &location.project_id,
                    &location.id,
                    &NewSessionKind::Provider(provider),
                    CreateOptions {
                        picks: Some(&picks),
                        flow: flow.as_ref(),
                        ..CreateOptions::default()
                    },
                )),
            };
            match made {
                Ok(id) => id,
                Err(error) => {
                    tracing::warn!(task, error = %error.message, "board: no new session");
                    if error.code == ErrorCode::Refused {
                        store(None).map_err(internal)?;
                    }
                    return Ok(());
                }
            }
        }
    };
    if !queue
        .queue
        .replace_session(unit, h.session, &new, queue.now)
        .map_err(internal)?
    {
        return Ok(());
    }
    tracing::info!(task, unit = unit.as_str(), "board: worker replaced");
    if at == Seen::Starting {
        // The old one may still come up, beside the new one.
        let stopped = env.directory.stop_session(&h.unit.daemon, h.session);
        if let Err(error) = env.handle.block_on(stopped) {
            tracing::warn!(task, error = %error.message, "board: a replaced session was not stopped");
        }
    }
    Ok(())
}

/// The id of the location where [`replace`] makes the new session: the root of a workspace that is laid
/// out again ([`workspace_of`]), which is not listed while it has no session, or else `location`.
fn place_of_new<'s>(
    snapshot: &'s Snapshot,
    unit: &StoredUnit,
    by_flow: bool,
    location: &'s Location,
) -> Option<&'s str> {
    if !by_flow || unit.workspace.is_none() {
        return Some(&location.id);
    }
    let area = CoordinatorAreaTag::of_workspace(&root_name(&unit_key(
        &unit.record.project,
        &unit.record.worktree,
    )));
    let mut projects = snapshot.projects.iter();
    let root = projects
        .find(|p| p.daemon_id == unit.daemon && p.coordinator.as_deref() == Some(&*area))?;
    let mut locations = snapshot.locations.iter();
    let at = locations.find(|l| l.project_id == root.id && l.is_default)?;
    Some(&at.id)
}

/// The workspace of `unit` as it was laid out at its start, for another session there by `flow`; `None`
/// for a unit over one repository. Without a flow its daemon may be of a release that starts no second
/// session this way.
fn workspace_of(
    unit: &StoredUnit,
    picks: &SessionPicks,
    flow: Option<&TaskFlowRef>,
) -> Option<WorkspaceAsk> {
    let (workspace, flow) = (unit.workspace.as_ref()?, flow?);
    let project = &unit.record.project;
    let name = unit_key(project, &unit.record.worktree);
    Some(WorkspaceAsk {
        project: Some(project.clone()),
        unit: root_name(&name),
        name,
        provider: micold_core::sessions::session::AiCli::ClaudeCode,
        first_prompt: String::new(),
        worktrees: workspace.sources.clone(),
        harness: workspace.harness.clone().unwrap_or_default(),
        picks: picks.clone(),
        flow: Some(flow.clone()),
        replaces: true,
    })
}

/// The agent session at `location`, if it is listed, that is neither one of `known` nor a unit's.
fn made(
    env: &SessionsEnv<'_>,
    snapshot: &Snapshot,
    h: &Held<'_>,
    location: Option<&str>,
    known: &[String],
) -> Result<Option<String>, CoordinatorCallError> {
    let units = env.queue.units.units().map_err(internal)?;
    let taken = |id: &str| units.iter().any(|u| u.session_id.as_deref() == Some(id));
    let found = snapshot.sessions.iter().find(|s| {
        location == Some(&*s.location_id)
            && s.kind == SessionKind::Structured
            && !known.contains(&s.id)
            && !taken(&s.id)
            && matches!(
                seen(snapshot, h.unit, Some(s)),
                Seen::Live { .. } | Seen::Starting
            )
    });
    Ok(found.map(|s| s.id.clone()))
}

fn phase_label(task: &StoredTask) -> &'static str {
    if task.place_in(Phase::Plan) {
        Phase::Plan.label()
    } else if task.place_in(Phase::Handoff) {
        Phase::Handoff.label()
    } else {
        Phase::Implement.label()
    }
}

/// What a resumed worker without a message is told.
fn go_on(task: &StoredTask) -> String {
    format!(
        "Your task is in {}: go on with it; `read_inbox` has what is new",
        phase_label(task)
    )
}

/// What a session that takes over a task reads first: the brief, the plan and the pull requests.
pub(super) fn task_so_far(task: &StoredTask, plan: Option<&str>, board: &Loaded) -> String {
    let mut text = task.brief.clone();
    if let Some(plan) = plan {
        text.push_str("\n\nThe recorded plan:\n\n");
        text.push_str(plan);
    }
    let prs: Vec<&str> = board
        .reports(&task.task.id)
        .iter()
        .map(|r| r.failure.pr.as_str())
        .collect();
    if !prs.is_empty() {
        text.push_str(&format!("\n\nIts pull requests: {}.", prs.join(", ")));
    }
    text
}

/// The first prompt of a session that takes over a task: [`task_so_far`] and where the rest is.
fn first_words(task: &StoredTask, plan: Option<&str>, board: &Loaded) -> String {
    let mut text = task_so_far(task, plan, board);
    text.push_str(&format!(
        "\n\n(You take over this task from an earlier session that worked in this directory: look at \
         what is there first. The task is in {}. Call the MCP tool `read_inbox`: it says why the \
         task came back and holds the answers to open questions.)",
        phase_label(task)
    ));
    text
}
