//! The sessions of the board's workers (#2814 M2, plan *Parking and resuming*). An item that needs no
//! worker, as in CI, has none running: its session is stopped and its unit parked, with the
//! conversation and the workspace kept (FR-030, FR-031). An item that comes back has the same
//! conversation resumed, or a new session in the same workspace when that fails three times (FR-032).
//! Each [`run`] compares what the board wants with what the daemons show, so a crash between two
//! steps is made good by the next run.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use micold_core::client_api::messages::{
    DaemonStatus, Location, LocationStatus, NewSessionKind, Session, SessionState, Snapshot,
};
use micold_core::orchestrator::board::{BlockCause, Phase};
use micold_core::orchestrator::{StoredUnit, UnitState};
use micold_core::protocol::messages::CoordinatorCallError;

use super::board::{advance, Projects};
use super::db::board::Loaded;
use super::db::queue::StoredTask;
use super::directory::{CreateOptions, LinkDirectory};
use super::messages::{unread_pointer, Pointer};
use super::queue::{internal, QueueEnv};

/// How long a claimed resume may take, in seconds: then it counts as failed.
const RESUME_SECS: i64 = 60;
/// The failed resumes after which the session is replaced.
const RESUME_TRIES: u32 = 3;
/// How long a stop may take to show, in seconds: then the session is taken as running.
const STOP_SECS: i64 = 30;

/// What the last look at the sessions saw: a session is parked, and a workspace lost, only when two
/// looks agree.
#[derive(Debug, Default)]
pub struct Looks {
    idle: Mutex<BTreeSet<String>>,
    lost: Mutex<BTreeSet<String>>,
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
    pub directory: &'a dyn LinkDirectory,
    /// Runs the directory's calls.
    pub handle: &'a tokio::runtime::Handle,
    /// The last look.
    pub looks: &'a Looks,
    /// Whether a daemon has room for one more session.
    pub room: &'a dyn Fn(&str) -> bool,
    /// Told of a unit whose session was found live again: its restarts count anew.
    pub came_up: &'a dyn Fn(&str),
}

/// The units whose item still needs them: one of these that exits is stopped, whatever its worker
/// reported before the item came back. **Blocking.**
pub fn needed_units(_env: &QueueEnv<'_>) -> Result<BTreeSet<String>, CoordinatorCallError> {
    Ok(BTreeSet::new())
}

/// An open item with the worker it has.
struct Held<'a> {
    task: &'a StoredTask,
    unit: &'a StoredUnit,
    session: &'a str,
    wants: bool,
}

fn held<'a>(board: &'a Loaded, units: &'a [StoredUnit]) -> Vec<Held<'a>> {
    board
        .tasks
        .iter()
        .filter(|t| t.is_open())
        .filter_map(|task| {
            let id = task.unit.as_deref()?;
            let unit = units.iter().find(|u| u.record.id.as_str() == id)?;
            (unit.record.state == UnitState::Running).then_some(Held {
                task,
                unit,
                session: unit.session_id.as_deref()?,
                wants: board.wants_session(&task.task.id),
            })
        })
        .collect()
}

/// Where the snapshot shows a session.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// Its process runs; `idle` when it is in no turn.
    Live { idle: bool },
    /// Its process does not run, or the daemon does not know it.
    Down,
    /// Its daemon does not answer.
    Unknown,
}

fn seen(snapshot: &Snapshot, unit: &StoredUnit, session: Option<&Session>) -> Seen {
    let online = |d: &micold_core::client_api::messages::Daemon| {
        d.id == unit.daemon && d.status == DaemonStatus::Online
    };
    if !snapshot.daemons.iter().any(online) {
        return Seen::Unknown;
    }
    match session {
        None => Seen::Down,
        Some(s) if !s.reachable => Seen::Unknown,
        Some(s) => match s.state {
            SessionState::Stopped | SessionState::Error => Seen::Down,
            // A session that waits is at its prompt: the item needs no answer of it any more.
            SessionState::Working => Seen::Live { idle: false },
            SessionState::Waiting | SessionState::Idle => Seen::Live {
                idle: !s.agents.iter().any(|a| a.running),
            },
        },
    }
}

/// The location `unit` works in: its session's, or the one of its branch when the daemon does not
/// know the session any more.
fn location_of<'s>(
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
fn is_lost(snapshot: &Snapshot, unit: &StoredUnit, session: Option<&Session>) -> bool {
    let at = location_of(snapshot, unit, session);
    match at {
        Some(location) => location.status == LocationStatus::Missing,
        // A live unit whose session went is `gone_sessions`' to settle.
        None => session.is_none() && unit.is_parked(),
    }
}

/// Parks, resumes and replaces the sessions of the board's workers and marks the items whose
/// workspace is gone. The pointers to type, and whether a session was to change, which the board may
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
    let held = held(&board, &units);
    // The daemons are asked only when a session is to change, and now and then for a workspace that
    // went and a parked session somebody started.
    let due = held.iter().any(|h| h.wants == h.unit.is_parked());
    if held.is_empty() || !(due || queue.now % 10 < 2) {
        return Ok((pointers, false));
    }
    let snapshot = env.handle.block_on(env.directory.list());
    let (mut idle, mut missing, mut lost) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for h in &held {
        let session = snapshot.sessions.iter().find(|s| s.id == h.session);
        let at = seen(&snapshot, h.unit, session);
        let id = h.unit.record.id.as_str();
        let marked = h.task.blocks().contains(&BlockCause::WorkspaceLost);
        if at == Seen::Unknown {
            // Nothing is known of it: its mark stays.
            if marked {
                lost.insert(id.to_owned());
            }
            continue;
        }
        if is_lost(&snapshot, h.unit, session) && twice(&env.looks.lost, &mut missing, id) {
            lost.insert(id.to_owned());
            continue;
        }
        if h.wants {
            if h.unit.is_parked() {
                pointers.extend(bring_back(env, &board, h, &snapshot, session, at)?);
            }
        } else {
            leave(env, &units, h, session, at, &mut idle)?;
        }
    }
    keep(&env.looks.idle, idle);
    keep(&env.looks.lost, missing);
    let marked = |h: &&Held<'_>| h.task.blocks().contains(&BlockCause::WorkspaceLost);
    let marked: BTreeSet<String> = held
        .iter()
        .filter(marked)
        .map(|h| h.unit.record.id.as_str().to_owned())
        .collect();
    let changed = due || marked != lost;
    if marked != lost {
        let projects = Projects {
            lost: Some(lost),
            ..Projects::default()
        };
        pointers.extend(advance(queue, &projects)?);
    }
    Ok((pointers, changed))
}

/// The item needs no session: a live one is parked once two looks found it in no turn, and one that
/// ended by itself is parked where it is.
fn leave(
    env: &SessionsEnv<'_>,
    units: &[StoredUnit],
    h: &Held<'_>,
    session: Option<&Session>,
    at: Seen,
    idle: &mut BTreeSet<String>,
) -> Result<(), CoordinatorCallError> {
    let queue = &env.queue;
    let (task, unit) = (h.task.task.id.as_str(), &h.unit.record.id);
    if h.task.machine_wait {
        queue
            .queue
            .set_machine_wait(task, false)
            .map_err(internal)?;
    }
    let stop = match at {
        Seen::Live { idle: true } => twice(&env.looks.idle, idle, h.session),
        Seen::Down => false,
        Seen::Live { idle: false } | Seen::Unknown => return Ok(()),
    };
    let ended = at == Seen::Down && session.is_some() && !h.unit.is_parked();
    if !(stop || ended)
        || !queue
            .queue
            .park(units, task, unit, queue.now)
            .map_err(internal)?
        || !stop
    {
        return Ok(());
    }
    tracing::info!(task, unit = unit.as_str(), "board: worker parked");
    if let Err(error) = env
        .handle
        .block_on(env.directory.stop_session(&h.unit.daemon, h.session))
    {
        // It still shows as live, so a later look stops it.
        tracing::warn!(task, error = %error.message, "board: a parked session was not stopped");
    }
    Ok(())
}

/// The parked worker of an item that needs it: resumed, or replaced, and told of its messages once it
/// is live.
fn bring_back(
    env: &SessionsEnv<'_>,
    board: &Loaded,
    h: &Held<'_>,
    snapshot: &Snapshot,
    session: Option<&Session>,
    at: Seen,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let queue = &env.queue;
    let store = queue.queue;
    let (task, unit) = (h.task.task.id.as_str(), &h.unit.record.id);
    let parking = h.unit.parking;
    let claimed = parking.resume_started_at;
    if matches!(at, Seen::Live { .. }) {
        let stopping = parking.at.is_some_and(|at| queue.now - at < STOP_SECS);
        if claimed.is_none() && stopping {
            return Ok(None);
        }
        store.unpark_unit(unit).map_err(internal)?;
        store.set_machine_wait(task, false).map_err(internal)?;
        tracing::info!(task, unit = unit.as_str(), "board: worker resumed");
        let coordinator = &h.task.task.coordinator;
        let unread = unread_pointer(&queue.message_env(), coordinator, h.session)?;
        return Ok(Some(unread.unwrap_or_else(|| Pointer {
            coordinator: coordinator.clone(),
            session: Some(h.session.to_owned()),
            text: go_on(h.task),
        })));
    }
    let mut failures = parking.resume_failures;
    if let Some(claimed) = claimed {
        if queue.now - claimed < RESUME_SECS {
            return Ok(None);
        }
        if !store.resume_failed(unit, claimed).map_err(internal)? {
            return Ok(None);
        }
        failures += 1;
    }
    if !(env.room)(&h.unit.daemon) {
        store.set_machine_wait(task, true).map_err(internal)?;
        return Ok(None);
    }
    store.set_machine_wait(task, false).map_err(internal)?;
    if !store.claim_resume(unit, queue.now).map_err(internal)? {
        return Ok(None);
    }
    if failures >= RESUME_TRIES {
        return replace(env, board, h, snapshot, session).map(|()| None);
    }
    if let Err(error) = env
        .handle
        .block_on(env.directory.restart_session(&h.unit.daemon, h.session))
    {
        tracing::warn!(task, error = %error.message, "board: a session was not resumed");
    }
    Ok(None)
}

/// Starts a new session in the workspace of `h`'s unit, for the claim this run holds, and gives it
/// the brief and the plan; its messages move to it with the store.
fn replace(
    env: &SessionsEnv<'_>,
    board: &Loaded,
    h: &Held<'_>,
    snapshot: &Snapshot,
    session: Option<&Session>,
) -> Result<(), CoordinatorCallError> {
    let queue = &env.queue;
    let task = h.task.task.id.as_str();
    let Some(location) = location_of(snapshot, h.unit, session) else {
        tracing::warn!(task, "board: no workspace for a new session");
        return Ok(());
    };
    // One that a crash left behind after it was made is taken, not a second one started.
    let known: BTreeSet<String> = queue
        .units
        .units()
        .map_err(internal)?
        .into_iter()
        .filter_map(|u| u.session_id)
        .collect();
    let left = snapshot.sessions.iter().find(|s| {
        s.location_id == location.id
            && !known.contains(&s.id)
            && matches!(seen(snapshot, h.unit, Some(s)), Seen::Live { .. })
    });
    let new = match left {
        Some(session) => session.id.clone(),
        None => {
            let provider = super::directory::provider_id(micold_core::session::AiCli::ClaudeCode);
            let made = env.handle.block_on(env.directory.create_session(
                &h.unit.daemon,
                &location.project_id,
                &location.id,
                &NewSessionKind::Provider(provider),
                CreateOptions::default(),
            ));
            match made {
                Ok(id) => id,
                Err(error) => {
                    tracing::warn!(task, error = %error.message, "board: no new session");
                    return Ok(());
                }
            }
        }
    };
    let unit = &h.unit.record.id;
    if !queue
        .queue
        .replace_session(unit, h.session, &new, queue.now)
        .map_err(internal)?
    {
        return Ok(());
    }
    tracing::info!(task, unit = unit.as_str(), "board: worker replaced");
    let plan = queue.queue.plan(task).map_err(internal)?;
    let prompt = first_words(h.task, plan.map(|(body, _)| body).as_deref(), board);
    if let Err(error) =
        env.handle.block_on(
            env.directory
                .send_prompt(&h.unit.daemon, &new, &prompt, Vec::new()),
        )
    {
        tracing::warn!(task, error = %error.message, "board: a new session got no brief");
    }
    Ok(())
}

fn phase_label(task: &StoredTask) -> &'static str {
    if task.place_in(Phase::Plan) {
        Phase::Plan.label()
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

/// The first prompt of a session that takes over a task: the brief, the plan and where the rest is.
fn first_words(task: &StoredTask, plan: Option<&str>, board: &Loaded) -> String {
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
    text.push_str(&format!(
        "\n\n(You take over this task from an earlier session that worked in this directory: look at \
         what is there first. The task is in {}. Call the MCP tool `read_inbox`: it says why the \
         task came back and holds the answers to open questions.)",
        phase_label(task)
    ));
    text
}
