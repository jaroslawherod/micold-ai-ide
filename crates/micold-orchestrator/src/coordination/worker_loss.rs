//! What a user does with the pods of workers (#2915, plan *Design* 6 and 7): remove a coordinator
//! with its workers or discard one kept pod, each only after seeing what would be lost, and what a
//! user may not do to a worker's daemon.

use std::collections::BTreeSet;
use std::sync::Arc;

use micold_core::access::audit::{NewAuditEntry, MAX_DETAIL_BYTES};
use micold_core::coordination::board::{Ending, MoveCause};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{Ended, TaskSeen, WorkerRecord, WorkerState};
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::client_api::classify::{changes_daemon, Changes};
use micold_core::platform::client_api::messages::{
    Daemon, DaemonStatus, ErrorCode, RequestBody, ServerBody, WorkerLoss,
};
use micold_core::workspaces::unsaved::{ReadState, UnsavedWork, Why};

use super::beside_store::Beside;
use super::board::{change_beside, Projects};
use super::board_sessions::{state_of, Seen};
use super::coordinator_runtime::{blocking, internal};
use super::daemons::{ListSessions, Provisioning, RestartSession};
use super::holds::{guard, units_at, wakes, Named};
use super::worker_place::task_seen;
use super::worker_pods::WorkerPods;
use super::worker_pods_store::PodWrite;
use crate::coordination::service::CoordinationService;
use crate::fleet::directory::ApiError;
use crate::fleet::provisioned_store::MadeFor;

/// Audit action of the workers' pods that went with their coordinator.
pub const WORKERS_REMOVED: &str = "coordinator.workers_removed";
/// Audit action of a kept or unreachable pod that a user discarded.
pub const WORKER_DISCARDED: &str = "worker.discarded";

/// How often a removal or a discard judges rows that change under it.
const TRIES: usize = 10;

/// What a removal knows of the user's consent.
pub enum Accept {
    /// The units whose loss the user confirmed; `None` from a client that cannot ask.
    Shown(Option<Vec<String>>),
    /// The removal was confirmed before and is finished now.
    Settled,
}

/// What was unsaved in `row`'s worker when it was read last.
fn last_read(row: &WorkerRecord) -> UnsavedWork {
    match (&row.unsaved, row.checked_at) {
        (None, Some(_)) => UnsavedWork::read(Vec::new()),
        (left, _) => left
            .as_deref()
            .and_then(|left| serde_json::from_str(left).ok())
            .unwrap_or_else(|| UnsavedWork::unknown(Why::Offline)),
    }
}

/// What `row` would lose; its unsaved work is read now, or was when it still had a pod (#2968).
/// A pod that was given back under the read answers nothing (#3190).
async fn loss_of(
    coordination: &Arc<CoordinationService>,
    pods: Option<&Arc<WorkerPods>>,
    row: &WorkerRecord,
) -> Result<WorkerLoss, ApiError> {
    let (mut unsaved, mut in_turn) = match pods {
        _ if row.is_without_pod() => (last_read(row), false),
        Some(pods) => tokio::join!(pods.unsaved_work(row), pods.in_turn(row)),
        // Nothing that could ask its daemon runs here.
        None => (UnsavedWork::unknown(Why::NotSupported), false),
    };
    if !row.is_without_pod() {
        let now = row_of(coordination, &row.unit).await?;
        if let Some(now) = now.filter(WorkerRecord::is_without_pod) {
            (unsaved, in_turn) = (last_read(&now), false);
        }
    }
    Ok(WorkerLoss {
        unit: row.unit.clone(),
        project: row.project.clone(),
        branch: row.branch.clone(),
        in_turn,
        digest: unsaved.digest(),
        unsaved,
    })
}

fn loses(loss: &WorkerLoss) -> bool {
    loss.in_turn || !loss.unsaved.is_empty()
}

/// Whether the pod of `row` may hold work: a start has none yet, and a release was decided.
fn may_hold_work(row: &WorkerRecord) -> bool {
    !matches!(row.state, WorkerState::Starting | WorkerState::Releasing)
}

fn rows_of(
    coordination: &CoordinationService,
    coordinator: &str,
) -> Result<Vec<WorkerRecord>, ApiError> {
    let mut rows = coordination.worker_pods.list().map_err(internal)?;
    rows.retain(|row| row.coordinator == coordinator);
    Ok(rows)
}

/// `losses` for the audit log: the units, the counts and names of what was lost, cut to its bound.
fn audit_text(rows: &[WorkerRecord], losses: &[WorkerLoss]) -> String {
    let of = |row: &WorkerRecord| {
        let place = format!("{} ({} {})", row.unit, row.project, row.branch);
        let Some(loss) = losses.iter().find(|l| l.unit == row.unit) else {
            return place;
        };
        if loss.unsaved.read == ReadState::Unknown {
            return format!("{place}: what was unsaved could not be read");
        }
        let lost = loss.unsaved.repositories.iter().map(|r| {
            let files = r.files.iter().map(|f| f.path.as_str());
            let commits = r.commits.iter().map(|c| c.short_hash.as_str());
            let names: Vec<&str> = files.chain(commits).collect();
            format!(
                " {}: {} files, {} commits, {} stashes [{}]",
                r.label,
                r.files_total,
                r.commits_total,
                r.stashes_total,
                names.join(", ")
            )
        });
        format!("{place}:{}", lost.collect::<String>())
    };
    let mut text = rows.iter().map(of).collect::<Vec<_>>().join("; ");
    if text.len() > MAX_DETAIL_BYTES {
        let mut end = MAX_DETAIL_BYTES - "...".len();
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("...");
    }
    text
}

pub(super) fn audited(
    coordination: &CoordinationService,
    actor: &str,
    action: &str,
    target: &str,
    detail: &str,
) -> Result<NewAuditEntry, ApiError> {
    let at = coordination.now().max(0).unsigned_abs();
    NewAuditEntry::new(at, actor, action, target, detail).map_err(internal)
}

/// End `rows` as `end` says with `beside` in one transaction, their starts cancelled on the board:
/// `false`, and nothing stored, when one is in another state by now. **Blocking.**
fn end_rows(
    coordination: &CoordinationService,
    rows: &[WorkerRecord],
    end: &Ended,
    mut beside: Beside,
) -> Result<bool, ApiError> {
    let env = coordination.queue_env();
    let pods = rows
        .iter()
        .filter_map(|row| {
            let ended = row.ended(end.clone(), env.now)?;
            if ended.is_lost() {
                super::worker_pods::tell_lost(coordination, &mut beside, &ended);
            }
            Some(PodWrite::put(row, ended))
        })
        .collect();
    beside.pods = pods;
    let stored = change_beside(&env, &Projects::default(), None, &beside, None, |board| {
        for row in rows.iter().filter(|r| r.state == WorkerState::Starting) {
            let task = row.task.as_deref();
            let open = |task: &&str| {
                let task = board.task(task);
                task.is_some_and(|t| t.is_open() && t.unit.is_none())
            };
            if let Some(task) = task.filter(open) {
                board.end(task, Ending::Cancelled, MoveCause::StartCancelled);
            }
        }
    });
    let Some(((), pointers)) = stored.map_err(|e| ApiError::new(ErrorCode::Internal, e.message))?
    else {
        return Ok(false);
    };
    env.outbox.park(env.now, pointers);
    coordination.messages_changed();
    if let Some(pods) = coordination.worker_service() {
        for row in rows {
            let starts = row.state == WorkerState::Starting;
            if let Some(instance) = row.instance.as_deref().filter(|_| starts) {
                pods.cancel_start(instance);
            }
            pods.drive(&row.unit);
        }
    }
    Ok(true)
}

/// Before `coordinator` is removed: all its workers' pods are released with it, in the transaction
/// that marks it `removing` (FR-020). `Some`: a worker would lose what `accept` does not name, and
/// nothing has changed.
pub(super) async fn remove_workers(
    coordination: &Arc<CoordinationService>,
    actor: &str,
    coordinator: &str,
    accept: &Accept,
) -> Result<Option<Vec<WorkerLoss>>, ApiError> {
    let pods = coordination.worker_service().cloned();
    let read = || {
        let (coordination, coordinator) = (Arc::clone(coordination), coordinator.to_owned());
        blocking(move || rows_of(&coordination, &coordinator))
    };
    for _ in 0..TRIES {
        let rows = read().await?;
        if rows.is_empty() && pods.is_none() {
            return Ok(None);
        }
        let asked = rows.iter().filter(|row| may_hold_work(row));
        let mut losses = match accept {
            Accept::Settled => Vec::new(),
            Accept::Shown(_) => {
                let reads = asked.map(|row| loss_of(coordination, pods.as_ref(), row));
                futures_util::future::try_join_all(reads).await?
            }
        };
        let checked: BTreeSet<String> = losses.iter().map(|l| l.unit.clone()).collect();
        losses.retain(loses);
        if let Accept::Shown(accepted) = accept {
            let known = |loss: &WorkerLoss| {
                let accepted = accepted.as_deref().unwrap_or_default();
                accepted.contains(&loss.unit)
            };
            match accepted {
                _ if losses.iter().all(known) => {}
                Some(_) => return Ok(Some(losses)),
                None => {
                    return Err(ApiError::refused(
                        "unsaved_work",
                        "its workers have unsaved work: remove it with a client that shows what \
                         would be lost",
                    ))
                }
            }
        }
        let _place = match &pods {
            Some(pods) => Some(pods.place_lock().await),
            None => None,
        };
        let settled = matches!(accept, Accept::Settled);
        let (coordination, actor) = (Arc::clone(coordination), actor.to_owned());
        let coordinator = coordinator.to_owned();
        let marked = blocking(move || {
            // Under the lock no start takes a place, so this is every worker there will be.
            let rows = rows_of(&coordination, &coordinator)?;
            let unseen = |row: &WorkerRecord| may_hold_work(row) && !checked.contains(&row.unit);
            if !settled && rows.iter().any(unseen) {
                return Ok(false);
            }
            let mut beside = Beside {
                removing: Some(coordinator.clone()),
                ..Beside::default()
            };
            let left: Vec<WorkerRecord> = rows
                .into_iter()
                .filter(|row| row.state != WorkerState::Releasing)
                .collect();
            if !left.is_empty() {
                let text = audit_text(&left, &losses);
                let entry = audited(&coordination, &actor, WORKERS_REMOVED, &coordinator, &text)?;
                beside.audits.push(entry);
            }
            end_rows(&coordination, &left, &Ended::Removed { by: actor }, beside)
        });
        if marked.await? {
            return Ok(None);
        }
    }
    Err(busy())
}

fn busy() -> ApiError {
    ApiError::refused("busy", "its workers are changing: try again in a moment")
}

fn not_kept() -> ApiError {
    ApiError::refused(
        "not_kept",
        "this worker's pod is neither kept for unsaved work nor unreachable",
    )
}

pub(super) async fn row_of(
    coordination: &Arc<CoordinationService>,
    unit: &str,
) -> Result<Option<WorkerRecord>, ApiError> {
    let (coordination, unit) = (Arc::clone(coordination), unit.to_owned());
    blocking(move || coordination.worker_pods.get(&unit).map_err(internal)).await
}

/// `discard_worker_pod`: release the kept or unreachable pod of `unit` with what is in it, once
/// `seen` names what is unsaved in it now (FR-019). A worker that comes back first stays (FR-034),
/// and one whose unit was not over is lost.
pub(crate) async fn discard(
    coordination: Arc<CoordinationService>,
    actor: String,
    unit: String,
    seen: String,
) -> Result<ServerBody, ApiError> {
    let pods = coordination.worker_service().cloned();
    for _ in 0..TRIES {
        let row = row_of(&coordination, &unit).await?;
        let row = row
            .filter(|row| matches!(row.state, WorkerState::Kept | WorkerState::Unreachable))
            .ok_or_else(not_kept)?;
        let loss = loss_of(&coordination, pods.as_ref(), &row).await?;
        if loses(&loss) && loss.digest != seen {
            return Ok(ServerBody::LossConfirmation {
                workers: vec![loss],
            });
        }
        let (coordination, actor) = (Arc::clone(&coordination), actor.clone());
        let stored = blocking(move || {
            let rows = [row];
            let text = audit_text(&rows, &[loss]);
            let unit = rows[0].unit.as_str();
            let beside = Beside {
                audits: vec![audited(
                    &coordination,
                    &actor,
                    WORKER_DISCARDED,
                    unit,
                    &text,
                )?],
                ..Beside::default()
            };
            end_rows(
                &coordination,
                &rows,
                &Ended::Discarded { by: actor },
                beside,
            )
        });
        if stored.await? {
            return Ok(ServerBody::Ok);
        }
    }
    Err(busy())
}

/// The row of a worker once a user asked for its session (#2968 FR-008 to FR-010); `None` when the pod
/// that is there stays for its work anyhow. The board brings back what its task asks for now, with its
/// slot, and the driver any other. **Blocking.**
fn wanted_row(
    coordination: &CoordinationService,
    row: &WorkerRecord,
    now: i64,
) -> Result<Option<WorkerRecord>, ApiError> {
    if row.state == WorkerState::Kept {
        return Ok(Some(row.wanted_by_hand(now)));
    }
    let failed = |e: String| ApiError::new(ErrorCode::Internal, e);
    let units = coordination.units.units();
    let units = units.map_err(|e| failed(e.to_string()))?;
    if !row.is_without_pod() {
        let task = task_seen(coordination, row, &units).map_err(failed)?;
        return Ok((task == Some(TaskSeen::Parked)).then(|| row.wanted_by_hand(now)));
    }
    let board = coordination.queue.board(&units).map_err(internal)?;
    let by_board = row.task.as_deref().is_some_and(|id| board.brings_back(id));
    Ok(Some(if by_board {
        row.tried_again(now)
    } else {
        row.wanted_by_hand(now)
    }))
}

/// Ask for the session of the worker of `unit` for a user: whether its pod has to come back for it.
/// **Blocking.**
fn want_back(coordination: &CoordinationService, unit: &str) -> Result<bool, ApiError> {
    let env = coordination.queue_env();
    for _ in 0..TRIES {
        let Some(row) = coordination.worker_pods.get(unit).map_err(internal)? else {
            return Ok(false);
        };
        let Some(wanted) = wanted_row(coordination, &row, env.now)? else {
            return Ok(false);
        };
        let beside = Beside {
            pods: vec![PodWrite::put(&row, wanted)],
            // One whose come-back failed for good is no longer failed.
            revived: (row.gave_up() && row.over.is_none()).then(|| row.unit.clone()),
            ..Beside::default()
        };
        let stored = change_beside(&env, &Projects::default(), None, &beside, None, |_| ());
        let stored = stored.map_err(|e| ApiError::new(ErrorCode::Internal, e.message))?;
        if stored.is_some() {
            coordination.messages_changed();
            return Ok(row.is_without_pod());
        }
    }
    Err(busy())
}

/// `start_worker_session`: the session of `unit` runs again, in a kept worker too, so that its work
/// can be saved (FR-019). One without a pod gets it back first, when there is room, with no further
/// call (#2968).
pub(crate) async fn start_session(
    directory: &dyn RestartSession,
    coordination: Arc<CoordinationService>,
    unit: String,
) -> Result<ServerBody, ApiError> {
    let (daemon, session, comes_back) = blocking({
        let (coordination, unit) = (Arc::clone(&coordination), unit.clone());
        move || {
            let units = coordination.units.units();
            let units = units.map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
            let stored = units.into_iter().find(|u| u.record.id.as_str() == unit);
            let stored =
                stored.ok_or_else(|| ApiError::new(ErrorCode::NotFound, "no such worker"))?;
            let row = coordination.worker_pods.get(&unit).map_err(internal)?;
            let may = match &row {
                Some(row) => matches!(row.state, WorkerState::Running | WorkerState::Kept),
                None => stored.record.state != UnitState::Done,
            };
            let session = stored.session_id.filter(|_| may).ok_or_else(not_kept)?;
            let comes_back = want_back(&coordination, &unit)?;
            Ok((stored.daemon, session, comes_back))
        }
    })
    .await?;
    if let Some(pods) = coordination.worker_service() {
        pods.drive(&unit);
    }
    if !comes_back {
        directory.restart_session(&daemon, &session).await?;
    }
    Ok(ServerBody::Ok)
}

/// `request` refused when it starts, or puts input into, the session of a worker whose task is on hold
/// or waits for room after it (#2956 FR-005). Only a request about a location asks the daemons. A worker
/// without a pod may be asked for while it waits: that starts nothing (#2968).
pub(crate) async fn refuse_on_hold(
    coordination: &Arc<CoordinationService>,
    directory: &dyn ListSessions,
    request: &RequestBody,
) -> Result<(), ApiError> {
    let Some(named) = wakes(request) else {
        return Ok(());
    };
    let snapshot = match named {
        Named::Location(_) => Some(directory.list().await),
        Named::Session(_) | Named::Unit(_) => None,
    };
    let request = request.clone();
    let coordination = Arc::clone(coordination);
    blocking(move || {
        let units = snapshot.as_ref().map(|_| coordination.units.units());
        let units = units.unwrap_or_else(|| Ok(Vec::new()));
        let units = units.map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
        let named: Vec<Named<'_>> = match (wakes(&request), &snapshot) {
            (Some(Named::Location(at)), Some(snapshot)) => units_at(snapshot, &units, at)
                .map(|u| Named::Unit(u.record.id.as_str()))
                .collect(),
            (named, _) => named.into_iter().collect(),
        };
        let is_gone = match &request {
            RequestBody::StartWorkerSession { unit } => {
                let row = coordination.worker_pods.get(unit).map_err(internal)?;
                row.is_some_and(|row| row.is_without_pod())
            }
            _ => false,
        };
        let mut refused = named
            .into_iter()
            .map(|n| guard(&coordination.queue, &*coordination.units, n));
        let refused = refused.find_map(Result::err);
        let refused = refused.filter(|e| !(is_gone && e.code == "waits_for_room"));
        refused.map_or(Ok(()), |e| {
            Err(match e.code.as_str() {
                "on_hold" | "waits_for_room" => ApiError::refused(&e.code, e.message),
                _ => ApiError::new(ErrorCode::Internal, e.message),
            })
        })
    })
    .await
}

/// `request` of a person starts the session of a finished task's worker: it is theirs until they end it,
/// so it is noted before it can be seen (#3060 FR-035). A start that comes to nothing lets go of it as a
/// session that ended does.
pub(crate) async fn person_starts(
    coordination: &Arc<CoordinationService>,
    directory: &dyn ListSessions,
    request: &RequestBody,
) -> Result<(), ApiError> {
    let snapshot = match request {
        // Refused, for nothing answers there: it makes the session nobody's, and takes it from nobody.
        RequestBody::RestartSession { daemon, .. }
            if is_out_of_reach(coordination, directory, daemon).await? =>
        {
            return Ok(());
        }
        RequestBody::RestartSession { .. } | RequestBody::StartWorkerSession { .. } => None,
        // The daemon starts a session that nothing hosts for them. The other requests of `wakes` are for
        // one that runs.
        RequestBody::SendPrompt { session, .. } => {
            let (coordination, session) = (Arc::clone(coordination), session.clone());
            let finished = blocking(move || {
                let worker = coordination.queue.finished_worker(Named::Session(&session));
                worker.map_err(internal)
            });
            if finished.await?.is_none() {
                return Ok(());
            }
            Some(directory.list().await)
        }
        RequestBody::SendReview { .. } => Some(directory.list().await),
        _ => return Ok(()),
    };
    let (coordination, request) = (Arc::clone(coordination), request.clone());
    blocking(move || {
        let queue = &coordination.queue;
        let start = |named| queue.person_starts(named, coordination.now());
        // One that runs already gets the text and was started by whoever did.
        let is_down = |id: &str| {
            let sessions = snapshot.iter().flat_map(|s| &s.sessions);
            let mut of_it = sessions.filter(|s| s.id == id);
            of_it.any(|s| state_of(s) == Seen::Down)
        };
        match (wakes(&request), &snapshot) {
            (Some(Named::Location(at)), Some(snapshot)) => {
                let units = coordination.units.units();
                let units = units.map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
                let is_down = |unit: &&StoredUnit| unit.session_id.as_deref().is_some_and(is_down);
                for unit in units_at(snapshot, &units, at).filter(is_down) {
                    start(Named::Unit(unit.record.id.as_str())).map_err(internal)?;
                }
            }
            (Some(Named::Session(session)), Some(_)) if !is_down(session) => {}
            (Some(named), _) => {
                start(named).map_err(internal)?;
            }
            (None, _) => {}
        }
        Ok(())
    })
    .await
}

/// Whether `daemon` is that of a worker whose pod is away (#2968), or comes back and is not linked yet. One whose
/// pod is about to go may still answer.
async fn is_out_of_reach(
    coordination: &Arc<CoordinationService>,
    directory: &dyn ListSessions,
    daemon: &str,
) -> Result<bool, ApiError> {
    let coordination = Arc::clone(coordination);
    let rows = blocking(move || coordination.worker_pods.list().map_err(internal)).await?;
    let its = rows
        .iter()
        .find(|row| row.instance.as_deref() == Some(daemon));
    match its.map(|row| row.pod) {
        // The link may be listed as online for a while after its pod went.
        Some(PodAt::Away) => return Ok(true),
        Some(PodAt::Resuming) => {}
        Some(PodAt::Present | PodAt::Suspending) | None => return Ok(false),
    }
    let daemons = directory.list().await.daemons;
    let is_online = |d: &Daemon| d.id == daemon && d.status == DaemonStatus::Online;
    Ok(!daemons.iter().any(is_online))
}

/// A person ended `session`: a finished worker's is no longer theirs, and its pod goes once all in it is
/// saved (#3060 FR-035).
pub(crate) async fn person_ended(
    coordination: Arc<CoordinationService>,
    session: String,
) -> Result<(), ApiError> {
    blocking(move || {
        let ended = coordination.queue.person_ended(&session);
        ended.map_err(internal)
    })
    .await
}

/// `request` refused when it changes a daemon that was made for one worker (FR-028): what a user
/// put there would go with the pod, and the pod's end is decided by its work.
pub(crate) async fn refuse_on_worker(
    coordination: &Arc<CoordinationService>,
    directory: &dyn Provisioning,
    request: &RequestBody,
) -> Result<(), ApiError> {
    let Some(changes) = changes_daemon(request) else {
        return Ok(());
    };
    let named: Vec<String> = match changes {
        Changes::Daemon(daemon) => vec![daemon.to_owned()],
        Changes::Placements(project, wanted) => {
            let (coordination, project) = (Arc::clone(coordination), project.to_owned());
            let wanted: BTreeSet<String> = wanted.iter().map(|p| p.daemon.clone()).collect();
            blocking(move || {
                let rows = coordination.projects().rows.list().map_err(internal)?;
                let row = rows.into_iter().find(|r| r.identity == project);
                let placements = row.map(|r| r.placements).unwrap_or_default();
                let now: BTreeSet<String> = placements.into_iter().map(|(d, _)| d).collect();
                Ok(now.symmetric_difference(&wanted).cloned().collect())
            })
            .await?
        }
    };
    if named.is_empty() {
        return Ok(());
    }
    let coordination = Arc::clone(coordination);
    let rows = blocking(move || coordination.worker_pods.list().map_err(internal)).await?;
    let removes = matches!(request, RequestBody::RemoveProvisionedDaemon { .. });
    for daemon in named {
        let mut a_workers = rows.iter().any(|r| r.instance.as_ref() == Some(&daemon));
        if !a_workers && !removes {
            // One that belongs to no worker may only be removed (FR-021).
            if let Some(provisioning) = directory.provisioning() {
                let row = provisioning.row(&daemon).await;
                let row = row.map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
                a_workers = row.is_some_and(|r| matches!(r.made_for, MadeFor::Worker { .. }));
            }
        }
        if a_workers {
            return Err(ApiError::refused(
                "worker_daemon",
                "this daemon was made for one worker of a coordinator and goes with it: close the \
                 worker's unit, or discard its pod where its coordinator shows it",
            ));
        }
    }
    Ok(())
}

/// `answer` to a `remove_provisioned_daemon` of `daemon`, which may be a worker's that belongs to
/// no worker (FR-021): the question names what is unsaved in it, and a removed one is refused from
/// then on.
pub(crate) async fn removed_orphan(
    coordination: Option<Arc<CoordinationService>>,
    daemon: &str,
    answer: ServerBody,
) -> ServerBody {
    let pods = coordination.and_then(|coordination| coordination.worker_service().cloned());
    let Some(pods) = pods else {
        return answer;
    };
    match answer {
        ServerBody::ConfirmationRequired {
            sessions,
            will_delete,
            ..
        } => ServerBody::ConfirmationRequired {
            sessions,
            will_delete,
            unsaved: Some(pods.unsaved_on(daemon).await).filter(|work| !work.is_empty()),
        },
        ServerBody::Removed { .. } => {
            let daemon = daemon.to_owned();
            tokio::spawn(async move { pods.release_daemon(&daemon).await });
            answer
        }
        _ => answer,
    }
}
