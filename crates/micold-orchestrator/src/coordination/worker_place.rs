//! The hands of a worker that gives its pod back and comes back on its files (#2968, plan *Design* 2
//! to 5): what the driver of its pod ([`super::worker_pods`]) reads for the rules of
//! [`micold_core::coordination::worker_place`], how its place is taken again, and what it was given.

use micold_core::coordination::board::Pool;
use micold_core::coordination::message::NewMessage;
use micold_core::coordination::placement::PlacedRepository;
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{
    Failure, InstanceSeen, Seen, TaskSeen, WorkerCause, WorkerRecord, WorkerState,
};
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::client_api::messages::Snapshot;
use micold_core::workspaces::repository::identity_label;

use serde_json::json;
use sqlx::AnyConnection;

use super::placing::placed_of;
use super::worker_pods::{of_worker, ref_of, text, WorkerPods};
use super::worker_pods_store::TookPlace;
use crate::coordination::board_store::Loaded;
use crate::coordination::queue_store::StoredTask;
use crate::coordination::service::CoordinationService;
use crate::fleet::link_start::project_holding;
use crate::workspaces::projects_store::ProjectRow;

impl WorkerPods {
    /// Add to what was `seen` of `row`'s worker, whose instance is `id`, what its way back and forth
    /// asks for.
    pub(super) async fn look_at_place(&self, row: &WorkerRecord, id: &str, seen: &mut Seen) {
        match row.pod {
            PodAt::Suspending => seen.away = self.hands.away(id).await,
            PodAt::Resuming => {
                let is_refused = matches!(
                    &seen.instance,
                    Some(InstanceSeen::Failed(Failure::Counted(
                        WorkerCause::NotOnline,
                        _
                    )))
                );
                if is_refused && self.hands.revoked(id).await {
                    let revoked = Failure::Counted(WorkerCause::Revoked, None);
                    seen.instance = Some(InstanceSeen::Failed(revoked));
                }
            }
            PodAt::Present | PodAt::Away => {}
        }
    }

    /// Read again what a worker of an open task is asked for and does, once its unsaved work was read: that
    /// takes a while, in which it may have been given work, or a person may have started its session.
    pub(super) async fn look_again(&self, row: &WorkerRecord, seen: &mut Seen) {
        let of_task = row.clone();
        let asked = self.db(move |coordination| {
            let units = coordination.units.units().map_err(text)?;
            let task = task_seen(coordination, &of_task, &units)?;
            Ok((task, has_person(&of_task, &units)))
        });
        let asked = asked.await;
        // One that cannot be read now is somebody's, as far as anybody knows.
        seen.by_person = asked.as_ref().map_or(true, |(_, by_person)| *by_person);
        if seen.task.is_none() {
            return;
        }
        // The same goes for its work.
        seen.task = asked.map_or(None, |(task, _)| task);
        if let Some(daemon) = row.instance.as_deref().filter(|_| seen.session.is_some()) {
            seen.session = self.sessions(daemon).await;
        }
    }

    /// Take a place for `row`'s pod, when nobody else goes first for the next one: whether the row is
    /// another one now. It goes after a waiting coordinator and first tasks, and before every other
    /// start (FR-007).
    pub(super) async fn take_place(&self, row: &WorkerRecord) -> bool {
        let _one_at_a_time = self.place_lock().await;
        let cluster = match self.cluster().await {
            Ok(cluster) => cluster,
            Err(error) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: the places were not read");
                return false;
            }
        };
        let asked = row.clone();
        let took = self
            .db(move |coordination| {
                let env = coordination.queue_env();
                // Read before what is kept: a later write makes the booking wait.
                let seen = coordination.worker_pods.board_version().map_err(text)?;
                let kept = || super::queue::kept_host_room(&env, None);
                let kept = coordination.queue.with_cluster(&cluster, kept);
                let kept = kept.transpose().map_err(|e| e.message)?;
                // Before the first look nobody knows whether a first task waits.
                if kept.is_none_or(|kept| kept.contains_key(&Pool::Pods)) {
                    return Ok(TookPlace::Waits);
                }
                let now = coordination.now();
                let took = coordination
                    .worker_pods
                    .take_place(&asked, &cluster, now, seen);
                took.map_err(text)
            })
            .await;
        match took {
            Ok(TookPlace::Done) => {
                if let Ok(coordination) = self.hands.coordination() {
                    coordination.messages_changed();
                }
                true
            }
            Ok(TookPlace::Changed) => true,
            Ok(TookPlace::Waits) => false,
            Err(error) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: no place was taken");
                false
            }
        }
    }

    /// Run the session of `row`'s worker again in its conversation, as **Start session** does in a pod
    /// that is there. It is asked again until it runs.
    pub(super) async fn restart_session(&self, row: &WorkerRecord) {
        let unit = row.unit.clone();
        let session = self.db(move |coordination| {
            let units = coordination.units.units().map_err(text)?;
            let mine = |u: &StoredUnit| u.record.id.as_str() == unit;
            Ok(units.into_iter().find(mine).and_then(|u| u.session_id))
        });
        let (Ok(Some(session)), Some(daemon), Ok(directory)) = (
            session.await,
            row.instance.as_deref(),
            self.hands.directory(),
        ) else {
            return;
        };
        if let Err(error) = directory.restart_session(daemon, &session).await {
            tracing::warn!(unit = row.unit, error = %error.message, "worker pod: its session does not run yet");
        }
    }
}

/// Whether a person has the session of `row`'s worker, whose task is finished (#3060 FR-035).
pub(super) fn has_person(row: &WorkerRecord, units: &[StoredUnit]) -> bool {
    let unit = units.iter().find(|u| u.record.id.as_str() == row.unit);
    unit.is_some_and(|u| u.person_since.is_some())
}

/// What the task of `row`'s worker asks of it (data-model.md *State table*); `None` once its unit is over.
/// The board is read only where that can end or bring back a pod. **Blocking.**
pub(super) fn task_seen(
    coordination: &CoordinationService,
    row: &WorkerRecord,
    units: &[StoredUnit],
) -> Result<Option<TaskSeen>, String> {
    if !matches!(row.state, WorkerState::Running | WorkerState::Unreachable) {
        return Ok(None);
    }
    let unit = units.iter().find(|u| u.record.id.as_str() == row.unit);
    let unit = unit.filter(|_| row.task.is_some());
    let Some(unit) = unit else {
        return Ok(Some(TaskSeen::Other));
    };
    let parked = unit.record.state == UnitState::Running && unit.is_parked();
    let works = unit.record.state == UnitState::Running && !parked;
    if works && row.unlinked_since.is_none() && !row.by_hand && !row.is_without_pod() {
        return Ok(Some(TaskSeen::Other));
    }
    let board = coordination.queue.board(units).map_err(text)?;
    let hands_off = |task: &StoredTask| board.hands_off(&task.task.id);
    let mut needed = board.tasks.iter().filter(|t| t.is_open() || hands_off(t));
    let task = needed.find(|t| t.unit.as_deref() == Some(row.unit.as_str()));
    Ok(Some(match task {
        Some(task) if hands_off(task) => TaskSeen::HandsOff,
        Some(task) if task.on_hold() => TaskSeen::OnHold,
        Some(task) if board.wants_session(&task.task.id) => TaskSeen::Wants,
        // It was brought back to read an answer, and the board has it again.
        Some(_) if works && row.by_hand => TaskSeen::Wants,
        Some(_) if parked => TaskSeen::Parked,
        _ => TaskSeen::Other,
    }))
}

/// Whether the open task of `unit` still has no work for it, as the caller's transaction, which holds the lock of
/// the board, sees both: it is on hold, or asks for no session and its unit is parked.
pub(super) async fn rests_in(
    conn: &mut AnyConnection,
    tenant: &str,
    board: &Loaded,
    unit: &str,
) -> Result<bool, sqlx::Error> {
    let mut open = board.tasks.iter().filter(|t| t.is_open());
    let Some(task) = open.find(|t| t.unit.as_deref() == Some(unit)) else {
        return Ok(false);
    };
    if task.on_hold() || board.wants_session_as_read(&task.task.id) {
        return Ok(task.on_hold());
    }
    let parked = sqlx::query(
        "SELECT id FROM units WHERE tenant_id = $1 AND id = $2 AND state = 'running' \
         AND parked_at IS NOT NULL",
    )
    .bind(tenant.to_owned())
    .bind(unit.to_owned())
    .fetch_optional(conn)
    .await?;
    Ok(parked.is_some())
}

/// What the coordinator reads once the pod of a worker that it was told is unreachable, or waits for
/// room, was given back (FR-004). `old` is the row before.
pub(super) fn put_away(
    coordination: &CoordinationService,
    old: &WorkerRecord,
    new: &WorkerRecord,
) -> NewMessage {
    let since = old.unlinked_since.unwrap_or(new.updated_at);
    let body = json!({
        "task": new.task,
        "ref": ref_of(coordination, new),
        "cause": "its task has no work for it now, so its workspace was put away: its files are kept and \
                  take no place",
        "next": "nothing: it comes back on its files when its task needs it. Do not start its work again",
    });
    of_worker(
        new,
        &format!(
            "{}:{}:{since}",
            CoordinatorEvent::WorkerPutAway.as_str(),
            new.unit
        ),
        CoordinatorEvent::WorkerPutAway,
        "a worker is no longer unreachable: it was put away",
        &body,
    )
}

/// Give the rows from before #2968 their project's repositories as what they received (research R6).
/// Those of a project that left the registry stay unknown. **Blocking.**
pub(super) fn fill_received(coordination: &CoordinationService) -> Result<(), String> {
    let mut rows = coordination.worker_pods.list().map_err(text)?;
    rows.retain(|row| row.received.is_none());
    if rows.is_empty() {
        return Ok(());
    }
    let projects = coordination.projects().rows.list().map_err(text)?;
    for row in rows {
        let Some(project) = projects.iter().find(|p| p.identity == row.project) else {
            continue;
        };
        let labels: Vec<String> = project
            .repositories
            .iter()
            .map(|r| r.label.clone())
            .collect();
        let filled = coordination.worker_pods.fill_received(&row.unit, &labels);
        filled.map_err(text)?;
    }
    Ok(())
}

/// The repositories that `row`'s worker received, each with its project on `daemon`; `None` when it is
/// not known what it received, or one of them is not there. What the `project` got since is not asked
/// for (FR-003).
pub(super) fn received_on(
    row: &WorkerRecord,
    project: Option<&ProjectRow>,
    snapshot: &Snapshot,
    daemon: &str,
) -> Option<Vec<(String, String)>> {
    let received = row
        .received
        .as_deref()
        .filter(|labels| !labels.is_empty())?;
    let placed = project.map(placed_of).unwrap_or_default();
    let of_label = |label: &String| {
        let there = match placed.iter().find(|r| r.label == *label) {
            Some(repository) => project_holding(&snapshot.projects, daemon, repository)?,
            // It left the project, or the project left the registry: its clone says what it is.
            None => {
                let own = PlacedRepository {
                    id: row.project.clone(),
                    label: label.clone(),
                    url: None,
                };
                let named = || {
                    snapshot.projects.iter().find(|p| {
                        p.daemon_id == daemon
                            && p.coordinator.is_none()
                            && (identity_label(&p.identity) == *label || p.name == *label)
                    })
                };
                let whole = (received.len() == 1).then_some(());
                let own = whole.and_then(|()| project_holding(&snapshot.projects, daemon, &own));
                own.or_else(named)?
            }
        };
        Some((label.clone(), there.id.clone()))
    };
    received.iter().map(of_label).collect()
}
