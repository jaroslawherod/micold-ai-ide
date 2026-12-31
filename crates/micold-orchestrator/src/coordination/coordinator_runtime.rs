//! The coordinator runtime service (#2460 M1, plan *Design* 2; FR-017, FR-018, FR-020, FR-021):
//! `start_coordinator_session` starts a created coordinator's session in its state area on a
//! daemon the user chose, `get_coordinator_runtime` reads where it stands, and
//! `remove_coordinator` removes its areas, now on an online daemon and when it next links on an
//! offline one. The orchestrator's records are the truth; a daemon's area may be lost.

use std::sync::Arc;

use micold_core::coordination::briefing::{ledger_mirror, Briefing};
use micold_core::coordination::coordinator::{CoordinatorRecord, SessionPicks};
use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::fleet::store::{CoordinatorStore as _, UnitStore as _};
use micold_core::platform::area_files::{AreaFilesAnswer, AreaFilesAsk};
use micold_core::platform::client_api::messages::WorkerLoss;
use micold_core::platform::client_api::messages::{
    CoordinatorBackupView, CoordinatorRuntimeView, ErrorCode,
};
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::sessions::session::AiCli;

use super::coordinator_runtime_store::{AreaRow, AreaState, RuntimeRow};
use super::daemons::{CoordinatorHost, ListSessions, StateAreas};
use super::messages::{store_event, MessageEnv, Pointer};
use super::worker_loss::Accept;
use crate::coordination::service::CoordinationService;
use crate::fleet::directory::ApiError;

/// Audit action of a started coordinator session (contracts/coordinator-api.md).
pub const COORDINATOR_SESSION_STARTED: &str = "coordinator.session_started";
/// Audit action of a `failed` coordinator started again (`start_coordinator`).
pub const COORDINATOR_STARTED: &str = "coordinator.started";
/// Audit action of a removed coordinator.
pub const COORDINATOR_REMOVED: &str = "coordinator.removed";

/// What a coordinator's runtime state reads as before its first start.
const NOT_STARTED: &str = "not_started";

/// One state-area request to a daemon (contracts/link-protocol.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AreaAsk {
    /// Start the coordinator's session in its area, creating the area unless it must exist.
    Start {
        /// The coordinator's id.
        coordinator: String,
        /// Its name, written to `coordinator.toml`.
        name: String,
        /// The briefing.
        first_prompt: String,
        /// Refuse `area_missing` instead of creating the area.
        require_existing_area: bool,
        /// What the session starts on (#2811).
        picks: SessionPicks,
    },
    /// Replace the area's `ledger.md`.
    Ledger {
        /// The coordinator's id.
        coordinator: String,
        /// The mirror's text.
        content: String,
    },
    /// List, read or write the area's files for the user (#3160).
    Files {
        /// The coordinator's id.
        coordinator: String,
        /// What is asked.
        ask: AreaFilesAsk,
    },
    /// Remove the area and its sessions.
    Remove {
        /// The coordinator's id.
        coordinator: String,
    },
}

impl AreaAsk {
    /// The link message carrying this request as `req`.
    pub fn into_message(self, req: u64) -> ClientMsg {
        match self {
            Self::Start {
                coordinator,
                name,
                first_prompt,
                require_existing_area,
                picks,
            } => ClientMsg::CoordinatorSessionStart {
                req,
                coordinator,
                name,
                provider: AiCli::ClaudeCode,
                first_prompt,
                require_existing_area,
                model: picks.model,
                effort: picks.effort,
            },
            Self::Ledger {
                coordinator,
                content,
            } => ClientMsg::CoordinatorLedgerWrite {
                req,
                coordinator,
                content,
            },
            Self::Files { coordinator, ask } => ClientMsg::CoordinatorAreaFiles {
                req,
                coordinator,
                ask,
            },
            Self::Remove { coordinator } => ClientMsg::CoordinatorAreaRemove { req, coordinator },
        }
    }
}

/// Start `coordinator`'s session in its state area on `daemon` (US5, FR-017, FR-021): briefed
/// from the orchestrator's records, the area and runtime recorded, the ledger mirror written.
pub async fn start_session(
    directory: &dyn CoordinatorHost,
    coordination: Arc<CoordinationService>,
    actor: String,
    coordinator: String,
    daemon: Option<String>,
) -> Result<CoordinatorRuntimeView, ApiError> {
    // #2778 R5: with no daemon named, the coordinator stays where its runtime row says it ran (its
    // session and state area are there); only one that never ran gets a daemon chosen for it. An
    // unknown or removed coordinator is refused as such, never `no_capacity`.
    let daemon = match daemon {
        Some(daemon) => daemon,
        None => {
            let recorded = blocking({
                let (coordination, coordinator) = (Arc::clone(&coordination), coordinator.clone());
                move || {
                    live(&coordination, &coordinator).map(|(_, row)| row.and_then(|r| r.instance))
                }
            })
            .await?;
            match recorded {
                Some(daemon) => daemon,
                None => choose(directory).await?,
            }
        }
    };
    let (record, previous) = blocking({
        let (coordination, coordinator, daemon) = (
            Arc::clone(&coordination),
            coordinator.clone(),
            daemon.clone(),
        );
        move || startable(&coordination, &coordinator, &daemon)
    })
    .await?;
    let started = start_in_area(
        directory,
        Arc::clone(&coordination),
        &record,
        &daemon,
        false,
        None,
    )
    .await?;
    let row = blocking({
        let (coordination, coordinator, daemon) = (
            Arc::clone(&coordination),
            coordinator.clone(),
            daemon.clone(),
        );
        move || {
            let now = coordination.now();
            let row = RuntimeRow {
                state: PodState::Running,
                running_since: Some(now),
                instance: Some(daemon),
                session: Some(started.session),
                last_briefing: Some(started.briefing),
                series_started_at: previous.map_or(now, |row| row.series_started_at),
                ..fresh(&coordinator, now)
            };
            coordination
                .coordinator_runtime
                .put(&row)
                .map_err(internal)?;
            coordination.audit(&actor, COORDINATOR_SESSION_STARTED, &coordinator, "");
            Ok(row)
        }
    })
    .await?;
    write_mirror(directory, coordination, &record, &daemon).await;
    Ok(view(&record, Some(&row)))
}

/// The daemon a coordinator with no named daemon starts on (#2778, R5, FR-012): the online one
/// with the fewest sessions, ties by id; `no_capacity`, naming no daemon, when none is online.
async fn choose(directory: &dyn ListSessions) -> Result<String, ApiError> {
    use micold_core::coordination::placement::{choose_daemon, Candidate};
    use micold_core::platform::client_api::messages::DaemonStatus;
    let snapshot = directory.list().await;
    let daemon_of_session = |session: &micold_core::platform::client_api::messages::Session| {
        let location = snapshot
            .locations
            .iter()
            .find(|l| l.id == session.location_id)?;
        let project = snapshot
            .projects
            .iter()
            .find(|p| p.id == location.project_id)?;
        Some(project.daemon_id.clone())
    };
    let candidates: Vec<Candidate> = snapshot
        .daemons
        .iter()
        .map(|d| Candidate {
            daemon: d.id.clone(),
            healthy: d.status != DaemonStatus::Offline,
            current_version: d.status == DaemonStatus::Online,
            headroom: true,
            load: snapshot
                .sessions
                .iter()
                .filter(|s| daemon_of_session(s).as_deref() == Some(d.id.as_str()))
                .count() as u64,
            placements: Default::default(),
            clonable: Default::default(),
            git_author: Some(false),
        })
        .collect();
    choose_daemon(&candidates, &[])
        .ok()
        .and_then(|ordered| ordered.into_iter().next())
        .ok_or_else(|| {
            ApiError::refused(
                "no_capacity",
                "no runtime has room to start this coordinator now",
            )
        })
}

/// A coordinator session a daemon started in the coordinator's state area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaSession {
    /// The session's id.
    pub session: String,
    /// The first prompt it was given.
    pub briefing: String,
}

/// Ask `daemon` to start `record`'s session in its state area, briefed from the orchestrator's
/// records (FR-011, FR-021): `briefing`, or the first one. The area is recorded first: a start that fails or loses its answer
/// after the daemon made the area still leaves it removable (FR-020). The runtime row is the
/// caller's: a chosen daemon's start writes it, a dedicated pod's start task saves its own.
pub async fn start_in_area(
    directory: &dyn StateAreas,
    coordination: Arc<CoordinationService>,
    record: &CoordinatorRecord,
    daemon: &str,
    require_existing_area: bool,
    briefing: Option<String>,
) -> Result<AreaSession, ApiError> {
    let coordinator = record.id.to_string();
    let (orders, defaults, rules) = blocking({
        let (coordinator, daemon) = (coordinator.clone(), daemon.to_owned());
        let (coordination, projects) = (Arc::clone(&coordination), record.projects.clone());
        move || {
            let store = &coordination.coordinator_runtime;
            let recorded = store.areas_of(&coordinator).map_err(internal)?;
            if !recorded.iter().any(|area| area.daemon == daemon) {
                store
                    .put_area(&AreaRow {
                        coordinator: coordinator.clone(),
                        daemon,
                        state: AreaState::Present,
                        created_at: coordination.now(),
                    })
                    .map_err(internal)?;
            }
            let orders = super::holds::briefed_orders(&coordination.queue_env(), &coordinator)
                .map_err(|e| ApiError::new(ErrorCode::Internal, e.message))?;
            let rules = coordination.rules_of_projects(&projects);
            Ok((orders, coordination.default_models_for_start(), rules))
        }
    })
    .await?;
    let briefing = briefing
        .unwrap_or_else(|| Briefing::first(record.name.clone(), record.projects.clone()).render())
        + &orders;
    let briefing = micold_core::coordination::briefing::append_rules(briefing, &rules);
    let started = directory
        .coordinator_area(
            daemon,
            AreaAsk::Start {
                coordinator,
                name: record.name.clone(),
                first_prompt: briefing.clone(),
                require_existing_area,
                // Its own model, else Settings' as it is now (#2992 FR-004).
                picks: record.choices.own.clone().or_model(&defaults.coordinator),
            },
        )
        .await
        .map_err(offline_refused)?;
    let OperationResult::CoordinatorSessionStarted { session, .. } = started else {
        return Err(ApiError::new(
            ErrorCode::Internal,
            "the daemon gave no coordinator session",
        ));
    };
    Ok(AreaSession {
        session: session.to_string(),
        briefing,
    })
}

/// Write the ledger mirror of `record`'s units to its area on `daemon`. The mirror follows the
/// records; a daemon that misses it gets the next one (FR-017).
pub async fn write_mirror(
    directory: &dyn StateAreas,
    coordination: Arc<CoordinationService>,
    record: &CoordinatorRecord,
    daemon: &str,
) {
    let (coordinator, name) = (record.id.to_string(), record.name.clone());
    let ledger = blocking({
        let coordinator = coordinator.clone();
        move || Ok(mirror(&coordination, &coordinator, &name))
    })
    .await
    .unwrap_or_default();
    let ask = AreaAsk::Ledger {
        coordinator,
        content: ledger,
    };
    if let Err(error) = directory.coordinator_area(daemon, ask).await {
        tracing::warn!(daemon, error = %error.message, "the coordinator ledger was not written");
    }
}

/// The files of `coordinator`'s state area (#3160), asked of the daemon that holds it. A write
/// that was stored is told to the coordinator; its pointer, if any, comes back to be typed.
/// Refused `area_missing` for a coordinator that was never started, `daemon_offline` and
/// `daemon_too_old`.
pub async fn area_files(
    directory: &dyn StateAreas,
    coordination: Arc<CoordinationService>,
    coordinator: String,
    ask: AreaFilesAsk,
) -> Result<(AreaFilesAnswer, Option<Pointer>), ApiError> {
    let row = blocking({
        let (coordination, coordinator) = (Arc::clone(&coordination), coordinator.clone());
        move || live(&coordination, &coordinator).map(|(_, row)| row)
    })
    .await?;
    let daemon = row.and_then(|row| row.instance).ok_or_else(|| {
        ApiError::refused(
            "area_missing",
            "this coordinator has no state area yet: start it once",
        )
    })?;
    let written = match &ask {
        AreaFilesAsk::Write { path, .. } => Some(path.clone()),
        AreaFilesAsk::List | AreaFilesAsk::Read { .. } => None,
    };
    let ask = AreaAsk::Files {
        coordinator: coordinator.clone(),
        ask,
    };
    let answered = directory
        .coordinator_area(&daemon, ask)
        .await
        .map_err(offline_refused)?;
    let OperationResult::CoordinatorAreaFiles(answer) = answered else {
        return Err(ApiError::new(
            ErrorCode::Internal,
            "the daemon gave no state area files",
        ));
    };
    let pointer = match (&answer, written) {
        (AreaFilesAnswer::Written { version }, Some(path)) => {
            let (version, coordination) = (version.clone(), Arc::clone(&coordination));
            blocking(move || Ok(state_changed(&coordination, &coordinator, &path, &version)))
                .await?
        }
        _ => None,
    };
    Ok((answer, pointer))
}

/// Tell `coordinator` that the user changed `path`. The write is stored whether or not the event
/// is: a failure is logged.
fn state_changed(
    coordination: &CoordinationService,
    coordinator: &str,
    path: &str,
    version: &str,
) -> Option<Pointer> {
    let now = coordination.now();
    let body = serde_json::json!({
        "path": path,
        "next": "the user changed this file of your state area: read it again before you go on, \
                 and keep what they wrote",
    });
    let env = MessageEnv {
        messages: &*coordination.messages,
        units: &*coordination.units,
        now,
    };
    store_event(
        &env,
        coordinator,
        &format!("state_changed:{path}:{version}:{now}"),
        CoordinatorEvent::StateChanged,
        &format!("The user changed {path}"),
        &body.to_string(),
    )
    .unwrap_or_else(|error| {
        tracing::warn!(coordinator, path, error = %error.message, "the change was not told");
        None
    })
}

/// `start_coordinator` (US2.3, FR-005): a `failed` coordinator with a dedicated pod begins a new
/// series of attempts, and its start task is spawned. Refused before anything is written when this
/// orchestrator makes no dedicated pods (no template, or no cluster client at boot); the write is
/// conditional on the row still `failed`, so of two concurrent starts one wins.
pub async fn restart(
    coordination: Arc<CoordinationService>,
    actor: String,
    coordinator: String,
) -> Result<CoordinatorRuntimeView, ApiError> {
    let (hooks, restarted) = blocking({
        let coordinator = coordinator.clone();
        move || {
            let (record, row) = live(&coordination, &coordinator)?;
            let Some(row) = row.filter(|row| row.placement == Placement::Dedicated) else {
                return Err(ApiError::refused(
                    "no_dedicated_pod",
                    "this coordinator has no daemon of its own",
                ));
            };
            let not_failed = |state: PodState| {
                ApiError::refused(
                    "not_failed",
                    format!("this coordinator is {}, not failed", state.as_str()),
                )
            };
            if row.state != PodState::Failed {
                return Err(not_failed(row.state));
            }
            let Some(hooks) = coordination.coordinator_hooks().cloned() else {
                return Err(ApiError::refused(
                    "pods_unavailable",
                    "this orchestrator cannot make a coordinator's daemon now",
                ));
            };
            let restarted = row.restarted(coordination.now());
            let store = &coordination.coordinator_runtime;
            if !store
                .put_if(&restarted, PodState::Failed)
                .map_err(internal)?
            {
                let now = store.get(&coordinator).map_err(internal)?;
                return Err(not_failed(now.map_or(PodState::Removed, |row| row.state)));
            }
            coordination.audit(&actor, COORDINATOR_STARTED, &coordinator, "");
            Ok((hooks, view(&record, Some(&restarted))))
        }
    })
    .await?;
    hooks.restarted(&coordinator);
    Ok(restarted)
}

/// `coordinator`'s runtime as a client sees it; a removed one still reads.
pub async fn get(
    coordination: Arc<CoordinationService>,
    coordinator: String,
) -> Result<CoordinatorRuntimeView, ApiError> {
    blocking(move || {
        let (record, row) = known(&coordination, &coordinator)?;
        // The area backup's head, size, time and cause, never its bytes (#2460 M4, FR-023).
        let backup = coordination
            .coordinator_runtime
            .backup_info(&coordinator)
            .map_err(internal)?
            .map(|info| CoordinatorBackupView {
                head: info.head,
                size: info.size,
                received_at: info.received_at,
                cause: info.cause,
            });
        Ok(CoordinatorRuntimeView {
            backup,
            ..view(&record, row.as_ref())
        })
    })
    .await
}

/// What came of a `remove_coordinator`.
pub enum Removal {
    /// It is removed, or its removal goes on.
    Done(Box<CoordinatorRuntimeView>),
    /// Nothing was done: these workers would lose work that the user did not confirm (#2915).
    Losing(Vec<WorkerLoss>),
}

/// Remove `coordinator` (FR-020, research R10): its runtime goes `removing`, each daemon holding
/// its area is asked to remove it, an unreachable one is marked `remove_pending`, then it is
/// `removed`. M12a's row stays: units keep their foreign key to it. A dedicated coordinator's pod
/// is released (#2460 FR-007, T030): `removing` is written first and wins over its start task's
/// every later write, the session ends with its area, a start in flight is cancelled and the
/// instance removed, and every area row goes, since no other daemon ever held its area. A second
/// removal while one runs does the same steps on what is left; one of them ends it `removed`.
pub async fn remove(
    directory: &dyn StateAreas,
    coordination: Arc<CoordinationService>,
    actor: String,
    coordinator: String,
    accept: &Accept,
) -> Result<Removal, ApiError> {
    blocking({
        let (coordination, coordinator) = (Arc::clone(&coordination), coordinator.clone());
        move || live(&coordination, &coordinator)
    })
    .await?;
    let losing = super::worker_loss::remove_workers(&coordination, &actor, &coordinator, accept);
    if let Some(workers) = losing.await? {
        return Ok(Removal::Losing(workers));
    }
    let (record, areas, removing) = blocking({
        let (coordination, coordinator) = (Arc::clone(&coordination), coordinator.clone());
        move || {
            let (record, _) = live(&coordination, &coordinator)?;
            let now = coordination.now();
            let store = &coordination.coordinator_runtime;
            // No row yet (never started): a fresh one, `removing`. A row removed meanwhile is
            // refused by the read below.
            if !store.mark_removing(&coordinator, now).map_err(internal)?
                && store.get(&coordinator).map_err(internal)?.is_none()
            {
                let removing = RuntimeRow {
                    state: PodState::Removing,
                    ..fresh(&coordinator, now)
                };
                store.put(&removing).map_err(internal)?;
            }
            let (_, row) = live(&coordination, &coordinator)?;
            let removing = row.ok_or_else(|| ApiError::new(ErrorCode::NotFound, "no runtime"))?;
            let areas = store.areas_of(&coordinator).map_err(internal)?;
            Ok((record, areas, removing))
        }
    })
    .await?;
    let dedicated = removing.placement == Placement::Dedicated;
    for area in areas {
        let reached = directory
            .coordinator_area(
                &area.daemon,
                AreaAsk::Remove {
                    coordinator: coordinator.clone(),
                },
            )
            .await;
        if let Err(error) = &reached {
            tracing::info!(daemon = %area.daemon, error = %error.message, "coordinator area removal pending");
        }
        let coordination = Arc::clone(&coordination);
        blocking(move || {
            let store = &coordination.coordinator_runtime;
            if reached.is_ok() || dedicated {
                store.delete_area(&area.coordinator, &area.daemon)
            } else {
                store.put_area(&AreaRow {
                    state: AreaState::RemovePending,
                    ..area
                })
            }
            .map_err(internal)
        })
        .await?;
    }
    if dedicated {
        let released = match (
            coordination.coordinator_hooks(),
            removing.instance.as_deref(),
        ) {
            (Some(hooks), Some(instance)) => {
                let released = hooks.release(instance).await;
                // Its running units went with its pod (FR-012, review A M3 F7).
                if released {
                    let coordination = Arc::clone(&coordination);
                    super::coordinator_hooks::stop_units_on(coordination, &coordinator, instance)
                        .await;
                }
                released
            }
            (None, Some(instance)) => {
                tracing::warn!(
                    instance,
                    "coordinator removed: its pod is not released here"
                );
                true
            }
            (_, None) => true,
        };
        // A pod that could not be released keeps the coordinator `removing`: the next removal,
        // or the next orchestrator's boot, releases it (review A M3 F4).
        if !released {
            tracing::warn!(
                coordinator,
                "coordinator removal: its pod was not released, left removing"
            );
            return Ok(Removal::Done(Box::new(view(&record, Some(&removing)))));
        }
    }
    let removed = blocking(move || {
        // Its open questions close `asker gone` and its running units are `done` (FR-026,
        // FR-036). After the pod's release: the units that went with its pod stay `stopped`.
        let env = super::messages::MessageEnv {
            messages: &*coordination.messages,
            units: &*coordination.units,
            now: coordination.now(),
        };
        coordination.withdraw_lost(&coordinator, |_| false);
        if let Err(error) = super::messages::close_coordinator(&env, &coordinator) {
            tracing::warn!(error = %error.message, "coordinator removal: messages not closed");
        }
        // Its queued and blocked tasks are cancelled (FR-068); its running ones settle as their
        // units did, on the capacity watch's next look.
        let queue = coordination.queue_env();
        if let Err(error) = super::queue::close_coordinator(&queue, &coordinator)
            .and_then(|()| super::queue::settle(&queue))
            .map(|pointers| queue.outbox.park(queue.now, pointers))
        {
            tracing::warn!(error = %error.message, "coordinator removal: queue not closed");
        }
        // Its PR monitors end and their records go with it (FR-075).
        if let Err(error) = coordination.prs.remove_coordinator(&coordinator) {
            tracing::warn!(%error, "coordinator removal: PR monitors not removed");
        }
        if let Err(error) = coordination.offers.remove_coordinator(&coordinator) {
            tracing::warn!(%error, "coordinator removal: offers of room not removed");
        }
        let removed = RuntimeRow {
            state: PodState::Removed,
            session: None,
            running_since: None,
            updated_at: coordination.now(),
            ..removing
        };
        let store = &coordination.coordinator_runtime;
        // Its area backup goes with its area rows (#2460 M4, FR-023): no bundle is stored after
        // `removing`, so none comes back.
        store.delete_backup(&coordinator).map_err(internal)?;
        if store
            .put_if(&removed, PodState::Removing)
            .map_err(internal)?
        {
            coordination.audit(&actor, COORDINATOR_REMOVED, &coordinator, "");
        }
        Ok(removed)
    })
    .await?;
    Ok(Removal::Done(Box::new(view(&record, Some(&removed)))))
}

/// Send the removals waiting for `daemon`, which has just linked (FR-020); each confirmed one is
/// forgotten, a failed one waits for the next link.
pub async fn remove_pending_on(
    directory: &dyn StateAreas,
    coordination: Arc<CoordinationService>,
    daemon: &str,
) {
    let pending = blocking({
        let (coordination, daemon) = (Arc::clone(&coordination), daemon.to_owned());
        move || {
            coordination
                .coordinator_runtime
                .pending_on(&daemon)
                .map_err(internal)
        }
    })
    .await;
    let pending = match pending {
        Ok(pending) => pending,
        Err(error) => {
            tracing::warn!(daemon, error = %error.message, "pending coordinator areas not read");
            return;
        }
    };
    for area in pending {
        let ask = AreaAsk::Remove {
            coordinator: area.coordinator.clone(),
        };
        if let Err(error) = directory.coordinator_area(daemon, ask).await {
            tracing::warn!(daemon, error = %error.message, "coordinator area not removed yet");
            continue;
        }
        let coordination = Arc::clone(&coordination);
        let forgotten = blocking(move || {
            coordination
                .coordinator_runtime
                .delete_area(&area.coordinator, &area.daemon)
                .map_err(internal)
        })
        .await;
        if let Err(error) = forgotten {
            tracing::warn!(daemon, error = %error.message, "removed coordinator area not forgotten");
        }
    }
}

/// The coordinator and its runtime row: the implicit coordinator is refused (FR-018), an
/// unknown one is `not_found`.
fn known(
    coordination: &CoordinationService,
    coordinator: &str,
) -> Result<(CoordinatorRecord, Option<RuntimeRow>), ApiError> {
    if coordinator == CoordinatorId::implicit().as_str() {
        return Err(ApiError::refused(
            "implicit_coordinator",
            "the implicit coordinator has no session of its own",
        ));
    }
    let record = coordination
        .coordinators
        .get(&CoordinatorId::new(coordinator))
        .map_err(|error| ApiError::new(ErrorCode::Internal, error.to_string()))?
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "no such coordinator"))?;
    let row = coordination
        .coordinator_runtime
        .get(coordinator)
        .map_err(internal)?;
    Ok((record, row))
}

/// [`known`], refusing a removed coordinator: every later request on it is refused (R10).
fn live(
    coordination: &CoordinationService,
    coordinator: &str,
) -> Result<(CoordinatorRecord, Option<RuntimeRow>), ApiError> {
    let (record, row) = known(coordination, coordinator)?;
    if row
        .as_ref()
        .is_some_and(|row| row.state == PodState::Removed)
    {
        return Err(ApiError::refused("removed", "this coordinator was removed"));
    }
    Ok((record, row))
}

/// [`live`] for a start on `daemon`: refused while it is being removed (R10), when it has a
/// dedicated pod, and while it runs on another daemon, so it never has two sessions (FR-013).
fn startable(
    coordination: &CoordinationService,
    coordinator: &str,
    daemon: &str,
) -> Result<(CoordinatorRecord, Option<RuntimeRow>), ApiError> {
    let (record, row) = live(coordination, coordinator)?;
    let Some(previous) = &row else {
        return Ok((record, row));
    };
    if previous.state == PodState::Removing {
        return Err(ApiError::refused(
            "removed",
            "this coordinator is being removed",
        ));
    }
    if previous.placement == Placement::Dedicated {
        return Err(ApiError::refused(
            "dedicated_pod",
            "this coordinator runs on a daemon of its own",
        ));
    }
    // Where the session runs is the row's `instance`, not where an area exists: a failed first
    // start elsewhere leaves a recorded area but no session.
    if previous.state == PodState::Running
        && previous.instance.as_deref().is_some_and(|d| d != daemon)
    {
        return Err(ApiError::refused(
            "running_elsewhere",
            "this coordinator runs on another daemon",
        ));
    }
    Ok((record, row))
}

/// The row of a coordinator with no dedicated pod that has none yet.
pub(super) fn fresh(coordinator: &str, now: i64) -> RuntimeRow {
    RuntimeRow {
        coordinator: coordinator.to_owned(),
        placement: Placement::None,
        state: PodState::Starting,
        cause: None,
        cause_detail: None,
        instance: None,
        attempts: 0,
        series_started_at: now,
        running_since: None,
        session: None,
        last_briefing: None,
        unlinked_since: None,
        updated_at: now,
    }
}

/// The ledger mirror of the coordinator's units; none when they cannot be read.
fn mirror(coordination: &CoordinationService, coordinator: &str, name: &str) -> String {
    let units = coordination.units.units().unwrap_or_else(|error| {
        tracing::warn!(coordinator, error = %error, "units not read for the ledger mirror");
        Vec::new()
    });
    let mine: Vec<_> = units
        .into_iter()
        .map(|unit| unit.record)
        .filter(|record| record.coordinator.as_str() == coordinator)
        .collect();
    ledger_mirror(name, &mine)
}

/// What a client sees: no daemon, no instance (SC-006).
pub(crate) fn view(record: &CoordinatorRecord, row: Option<&RuntimeRow>) -> CoordinatorRuntimeView {
    CoordinatorRuntimeView {
        coordinator: record.id.to_string(),
        name: record.name.clone(),
        placement: row
            .map_or(Placement::None, |row| row.placement)
            .as_str()
            .to_owned(),
        state: row.map_or(NOT_STARTED, |row| row.state.as_str()).to_owned(),
        cause: row.and_then(|row| row.cause.clone()),
        cause_detail: row.and_then(|row| row.cause_detail.clone()),
        attempts: row.map_or(0, |row| row.attempts),
        session: row.and_then(|row| row.session.clone()),
        briefing: row.and_then(|row| row.last_briefing.clone()),
        backup: None,
    }
}

/// An offline daemon reads as the refusal the contract names.
fn offline_refused(error: ApiError) -> ApiError {
    if error.code == ErrorCode::DaemonUnreachable {
        ApiError::refused("daemon_offline", error.message)
    } else {
        error
    }
}

pub(crate) fn internal(error: micold_core::fleet::store::StoreError) -> ApiError {
    ApiError::new(ErrorCode::Internal, error.to_string())
}

/// `work` on a blocking thread: the store blocks.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ApiError::new(ErrorCode::Internal, "the coordinator store failed"))?
}
