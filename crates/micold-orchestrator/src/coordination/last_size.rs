//! A user's choice to let a worker that waits for room go on at its last size (#3079, plan *Design*
//! 3): the row first, with its compare-and-set and the audit entry, then the flag of the instance
//! (research R2). The driver of its pod sets or drops the flag from then on.

use std::sync::Arc;

use micold_core::access::audit::NewAuditEntry;
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::WorkerRecord;
use micold_core::coordination::worker_resize::{Size, SizesSeen};
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::platform::client_api::messages::{ErrorCode, ServerBody};

use super::beside_store::Beside;
use super::board::{change_beside, Projects};
use super::coordinator_runtime::blocking;
use super::worker_diagnostics::Cluster;
use super::worker_loss::{audited, row_of};
use super::worker_pods_store::PodWrite;
use crate::coordination::service::CoordinationService;
use crate::fleet::directory::ApiError;
use crate::fleet::provisioning::crd::KeepLastSizeError;

/// Audit action of a choice to go on at the last size.
pub const LAST_SIZE_CHOSEN: &str = "worker.last_size_chosen";
/// Audit action of a choice that the cluster definitely did not take.
pub const LAST_SIZE_NOT_STORED: &str = "worker.last_size_not_stored";

/// How often a row that changed under the choice is read again.
const TRIES: usize = 5;

fn not_waiting() -> ApiError {
    ApiError::refused(
        "not_waiting_for_room",
        "this worker does not wait for room for a larger workspace",
    )
}

fn unavailable() -> ApiError {
    ApiError::refused(
        "cluster_unavailable",
        "the cluster did not answer: try again in a moment",
    )
}

/// `continue_at_last_size`: the next pod of the worker of `unit` has the size of its last one,
/// because `actor` chose so.
pub(crate) async fn choose(
    coordination: Arc<CoordinationService>,
    actor: String,
    unit: String,
) -> Result<ServerBody, ApiError> {
    let Some(pods) = coordination.worker_service().cloned() else {
        return Err(unavailable());
    };
    for _ in 0..TRIES {
        let row = row_of(&coordination, &unit)
            .await?
            .ok_or_else(not_waiting)?;
        if row.choosing().is_some() {
            return Ok(ServerBody::Ok);
        }
        if !row.waits_for_room() || row.pod != PodAt::Present {
            return Err(not_waiting());
        }
        let name = instance_name(row.instance.as_deref().ok_or_else(not_waiting)?);
        let instances = &pods.hands.template.instances;
        let Ok(Some(view)) = instances.get(&name).await else {
            return Err(unavailable());
        };
        let sizes = SizesSeen::of(None, view.spec.suspended, view.status.as_ref());
        if sizes.bound {
            return Err(ApiError::refused(
                "has_room",
                "its larger workspace has room by now",
            ));
        }
        let Some(applied) = sizes.applied else {
            return Err(ApiError::refused(
                "last_size_unknown",
                "the size of its last workspace is not known",
            ));
        };
        let cluster = Cluster::read(&pods, &coordination, &row.project).await;
        let in_force = cluster.in_force().ok_or_else(unavailable)?;
        if !in_force.asks_more_than(applied, sizes.counted) {
            return Err(not_waiting());
        }
        let stored = blocking({
            let (coordination, actor) = (Arc::clone(&coordination), actor.clone());
            let mut with_size = row.clone();
            with_size.last_size.get_or_insert_default().size = Some(applied);
            move || {
                let now = coordination.queue_env().now;
                let Some(chosen) = with_size.chosen(&actor, now, in_force, sizes.counted) else {
                    return Ok(false);
                };
                let detail = format!(
                    "{}: last size {}, size in force {}",
                    row.project,
                    words(applied),
                    words(in_force)
                );
                let audit = audited(&coordination, &actor, LAST_SIZE_CHOSEN, &row.unit, &detail)?;
                store(&coordination, &row, chosen, audit)
            }
        })
        .await?;
        if !stored {
            continue;
        }
        let kept = instances.set_keep_last_size(&name, true).await;
        if let Err(KeepLastSizeError::Refused(why)) = kept {
            tracing::warn!(unit, %why, "worker pod: its last size was refused");
            take_back(&coordination, &actor, &unit).await?;
            pods.drive(&unit);
            return Err(ApiError::refused(
                "not_stored",
                "the cluster did not take the choice: the worker waits as before",
            ));
        }
        pods.drive(&unit);
        return Ok(ServerBody::Ok);
    }
    Err(ApiError::refused(
        "busy",
        "this worker is changing: try again in a moment",
    ))
}

fn words(size: Size) -> String {
    format!("{} memory, {} CPU", size.memory(), size.cpu_limit())
}

/// The row of `unit` waits again, once the cluster definitely refused the flag.
pub(super) async fn take_back(
    coordination: &Arc<CoordinationService>,
    actor: &str,
    unit: &str,
) -> Result<(), ApiError> {
    for _ in 0..TRIES {
        let Some(row) = row_of(coordination, unit).await? else {
            return Ok(());
        };
        let stored = blocking({
            let (coordination, actor) = (Arc::clone(coordination), actor.to_owned());
            move || {
                let Some(waits) = row.not_stored(coordination.queue_env().now) else {
                    return Ok(true);
                };
                let audit = not_stored_audit(&coordination, &actor, &row)?;
                store(&coordination, &row, waits, audit)
            }
        })
        .await?;
        if stored {
            break;
        }
    }
    Ok(())
}

/// The audit entry of the choice of `row` that the cluster did not take, by the one who made it.
fn not_stored_audit(
    coordination: &CoordinationService,
    actor: &str,
    row: &WorkerRecord,
) -> Result<NewAuditEntry, ApiError> {
    let detail = row.choosing().map_or_else(String::new, |choice| {
        format!(
            "{}: last size {}, size in force {}",
            row.project,
            words(choice.size),
            words(choice.in_force)
        )
    });
    audited(
        coordination,
        actor,
        LAST_SIZE_NOT_STORED,
        &row.unit,
        &detail,
    )
}

/// Write `new` over `old` with `audit` in one transaction: `false`, and nothing stored, when the row
/// is another by now. **Blocking.**
fn store(
    coordination: &CoordinationService,
    old: &WorkerRecord,
    new: WorkerRecord,
    audit: NewAuditEntry,
) -> Result<bool, ApiError> {
    let env = coordination.queue_env();
    let beside = Beside {
        pods: vec![PodWrite::put(old, new)],
        audits: vec![audit],
        ..Beside::default()
    };
    let stored = change_beside(&env, &Projects::default(), None, &beside, None, |_| ());
    let stored = stored.map_err(|e| ApiError::new(ErrorCode::Internal, e.message))?;
    let Some(((), pointers)) = stored else {
        return Ok(false);
    };
    env.outbox.park(env.now, pointers);
    coordination.messages_changed();
    Ok(true)
}
