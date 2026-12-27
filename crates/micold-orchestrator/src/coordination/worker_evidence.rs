//! What a worker's daemon and the listener say of its size and failures (#2996, FR-003, FR-005,
//! FR-040): the driver of the worker's pod asks [`worker_tuning::look`] at each of its looks, and
//! stores the evidence, the row's columns and the message to the coordinator in one transaction.

use micold_core::coordination::message::{
    MessageState, MessageStore as _, NewMessage, StoredMessage,
};
use micold_core::coordination::worker_pod::{step, Change, Seen, WorkerRecord, WorkerState};
use micold_core::coordination::worker_tuning::{
    self, EvidenceKind, Health, Sources, WorkerFailure,
};
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::DaemonInstanceStatus;
use serde_json::{json, Value};

use super::unit_supervision::INTERRUPTED_EVENT;
use super::worker_evidence_store::Tell;
use super::worker_pods::{of_worker, ref_of, text, told, WorkerPods, FAILED_EVENT};
use crate::coordination::service::CoordinationService;
use crate::fleet::edge_controller::parse_rfc3339;

/// At every how many looks the instance of a linked worker is read: what the listener writes is
/// known within a quarter of the minute that a message has (FR-005).
const STATUS_LOOKS: u32 = 8;

/// How far the clocks of the cluster and of the orchestrator may be apart, for what belongs to one
/// absence.
const CLOCKS_SECS: i64 = 60;

fn secs(at: u64) -> i64 {
    i64::try_from(at).unwrap_or(i64::MAX)
}

impl WorkerPods {
    /// Look at what `row`'s worker failed of and used, and tell its coordinator, before the change
    /// is stored that what was `seen` of it makes. `status` is that of its instance, when this look
    /// read it already; `status_age` is kept from look to look.
    pub(super) async fn measure(
        &self,
        row: &WorkerRecord,
        seen: &Seen,
        status: Option<DaemonInstanceStatus>,
        status_age: &mut u32,
    ) {
        let Some(id) = row.instance.as_deref() else {
            return;
        };
        if row.over.is_some() || row.state == WorkerState::Releasing {
            return;
        }
        let shared = self.shared.upgrade();
        let facts = shared.as_ref().and_then(|s| s.facts().of(id));
        let linked = seen.linked == Some(true);
        let away = !linked || row.state != WorkerState::Running || row.unlinked_since.is_some();
        let turns = shared.as_ref().map(|s| &s.unit_supervision);
        // The message of a cut-off turn waits for what the listener says.
        let awaited = turns.is_some_and(|turns| turns.is_cut_off_untold(&row.unit));
        let status = match status {
            None if away || awaited || *status_age == 0 => self.status(id).await,
            read => read,
        };
        *status_age = (*status_age + 1) % STATUS_LOOKS;
        if facts.is_none() && status.is_none() {
            return;
        }
        let tells = step(row, seen, &self.bounds).change == Some(Change::Unreachable);
        let in_turn = turns.is_some_and(|turns| turns.cuts_off_a_turn(&row.unit));
        let row = row.clone();
        let unit = row.unit.clone();
        let stored = self
            .db(move |coordination| {
                let Some(known) = coordination
                    .worker_evidence
                    .health(&row.unit)
                    .map_err(text)?
                else {
                    return Ok(None);
                };
                let ended = status.as_ref().and_then(|s| s.last_termination.as_ref());
                let now = coordination.now();
                let sources = Sources {
                    row: &row,
                    facts: facts.as_ref().map(|f| (&f.facts, secs(f.wall_secs))),
                    status: status.as_ref(),
                    ended_at: ended
                        .and_then(|end| parse_rfc3339(&end.finished_at))
                        .map(secs),
                    now,
                    linked,
                    told_away: tells.then(|| absence_from(row.unlinked_since.unwrap_or(now))),
                    in_turn,
                };
                let Some(mut found) = worker_tuning::look(&known, &sources) else {
                    return Ok(None);
                };
                if !found.tell.is_empty() {
                    let all = coordination.messages.list(&row.coordinator).map_err(text)?;
                    found
                        .tell
                        .retain(|failure| !is_told_as_cut_off(&all, &row.unit, failure));
                }
                let tell: Vec<Tell> = found
                    .tell
                    .iter()
                    .map(|f| tell(coordination, &row, f))
                    .collect();
                let told_now = coordination
                    .worker_evidence
                    .record(&row, &found, &tell, now)
                    .map_err(text)?;
                let env = coordination.queue_env();
                let messages = told_now.unwrap_or_default();
                if messages.is_empty() {
                    return Ok(None);
                }
                let pointers = super::messages::pointers_of(&env.message_env(), &messages);
                pointers.map(Some).map_err(told)
            })
            .await;
        match stored {
            Ok(None) => {}
            Ok(Some(pointers)) => self.tell(pointers).await,
            Err(error) => {
                tracing::warn!(unit, %error, "worker pod: what it failed of was not stored");
            }
        }
    }

    async fn status(&self, id: &str) -> Option<DaemonInstanceStatus> {
        match self.hands.template.instances.get(&instance_name(id)).await {
            Ok(view) => view?.status,
            Err(error) => {
                tracing::warn!(
                    id,
                    ?error,
                    "worker pod: the status of its instance was not read"
                );
                None
            }
        }
    }

    /// Delete the evidence whose time is over (FR-040).
    pub(super) async fn expire_evidence(&self) {
        let done = self.db(|coordination| {
            coordination
                .worker_evidence
                .expire(coordination.now())
                .map_err(text)
        });
        if let Err(error) = done.await {
            tracing::warn!(%error, "worker evidence: what is over was not deleted");
        }
    }
}

/// Whether the message of a cut-off turn of `unit` in `all` names what `failure` is (#2995 FR-037): the
/// one of this failure, or an earlier one that is unread.
fn is_told_as_cut_off(
    all: &[(StoredMessage, MessageState)],
    unit: &str,
    failure: &WorkerFailure,
) -> bool {
    all.iter().any(|(stored, state)| {
        let message = &stored.message;
        let of_unit = message.unit.as_deref() == Some(unit);
        if !of_unit || message.event_type.as_deref() != Some(INTERRUPTED_EVENT) {
            return false;
        }
        let body: Value = serde_json::from_str(&message.body).unwrap_or_default();
        body["reason"] == failure.kind.as_str()
            && (state.acked_at.is_none() || body["at"] == failure.at)
    })
}

/// What is kept of the size and the failures of `unit`'s worker; `None` for one without a pod of its own.
pub(super) fn health_of(coordination: &CoordinationService, unit: &str) -> Option<Health> {
    match coordination.worker_evidence.health(unit) {
        Ok(health) => health,
        Err(error) => {
            tracing::warn!(unit, %error, "worker pod: what it failed of was not read");
            None
        }
    }
}

/// Add to the `body` of a message what `failure` it tells.
pub(super) fn name_failure(body: &mut Value, failure: &WorkerFailure) {
    body["reason"] = json!(failure.kind.as_str());
    if let Some(limit) = &failure.limit {
        body["limit"] = json!(limit);
    }
    if let Some(code) = failure.exit_code {
        body["exit_code"] = json!(code);
    }
}

/// `worker_failed` for `failure` of `row`'s worker.
fn tell(coordination: &CoordinationService, row: &WorkerRecord, failure: &WorkerFailure) -> Tell {
    let same = format!("{FAILED_EVENT}:{}:{}:", row.unit, failure.kind.as_str());
    let mut body = json!({
        "unit": row.unit,
        "task": row.task,
        "ref": ref_of(coordination, row),
        "cause": format!("its workspace {}", failure.words()),
        "next": "get_worker_diagnostics has more",
    });
    name_failure(&mut body, failure);
    let subject = format!("a worker {}", failure.kind.words());
    let key = format!("{same}{}", failure.source);
    let message: NewMessage = of_worker(row, &key, FAILED_EVENT, &subject, &body);
    Tell { message, same }
}

fn last_failure(coordination: &CoordinationService, row: &WorkerRecord) -> Option<WorkerFailure> {
    health_of(coordination, &row.unit)?.failure
}

/// When the first failure can have been that belongs to the absence that began at `since`.
pub(super) fn absence_from(since: i64) -> i64 {
    since - CLOCKS_SECS
}

/// What the attempt that ends now failed of, `row` being the worker's row before its end, for
/// `worker_start_failed`, whose own cause names what kept the pod from starting already. A start
/// can also end between two attempts, by itself.
pub(super) fn of_start(coordination: &CoordinationService, row: &WorkerRecord) -> Option<String> {
    row.step?;
    let failure = last_failure(coordination, row)?;
    let named = matches!(
        failure.kind,
        EvidenceKind::NoRoom | EvidenceKind::CouldNotStart
    );
    (!named && failure.attempt == row.attempts).then(|| failure.words())
}

/// Why `row`'s worker is away `since` then, for `worker_unreachable`.
pub(super) fn of_absence(
    coordination: &CoordinationService,
    row: &WorkerRecord,
    since: i64,
) -> Option<String> {
    let failure = last_failure(coordination, row)?;
    (failure.at >= absence_from(since)).then(|| failure.words())
}
