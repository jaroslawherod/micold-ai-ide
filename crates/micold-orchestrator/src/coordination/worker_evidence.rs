//! What a worker's daemon and the listener say of its size and failures (#2996, FR-003, FR-005,
//! FR-040): the driver of the worker's pod asks [`worker_tuning::look`] at each of its looks, and
//! stores the evidence, the row's columns and the message to the coordinator in one transaction.

use micold_core::coordination::message::{
    MessageState, MessageStore as _, NewMessage, StoredMessage,
};
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::coordination::worker_pod::{step, Change, Seen, WorkerRecord, WorkerState};
use micold_core::coordination::worker_settings_view::Setting;
use micold_core::coordination::worker_tuning::{
    self, EvidenceKind, Found, Health, Sources, WorkerFailure,
};
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::worker_settings::source_hash;
use micold_core::fleet::daemon_instance::{DaemonInstanceStatus, WorkerSettingsSpec};
use micold_core::fleet::worker_report::WorkerReport;
use micold_core::platform::protocol::hashing::sha256_hex;
use serde_json::{json, Value};

use super::worker_diagnostics::Cluster;
use super::worker_evidence_store::{SettingReport, Tell, Unless};
use super::worker_pods::{of_worker, ref_of, text, told, Memory, WorkerPods};
use crate::coordination::service::CoordinationService;
use crate::fleet::edge_controller::parse_rfc3339;

/// At every how many looks the instance of a linked worker is read: what the listener writes is
/// known within a quarter of the minute that a message has (FR-005).
const STATUS_LOOKS: u32 = 8;

/// How far the clocks of the cluster and of the orchestrator may be apart, for what belongs to one
/// absence.
const CLOCKS_SECS: i64 = 60;

/// The start of the process and the report that a look has judged.
pub(super) type Reported = Option<(Option<u64>, WorkerReport)>;

fn secs(at: u64) -> i64 {
    i64::try_from(at).unwrap_or(i64::MAX)
}

impl WorkerPods {
    /// Look at what `row`'s worker failed of and used, and tell its coordinator, before the change
    /// is stored that what was `seen` of it makes. `status` is that of its instance, when this look
    /// read it already; `memory` is kept from look to look.
    pub(super) async fn measure(
        &self,
        row: &WorkerRecord,
        seen: &Seen,
        status: Option<DaemonInstanceStatus>,
        memory: &mut Memory,
    ) {
        let Some(id) = row.instance.as_deref() else {
            return;
        };
        if row.over.is_some() || row.state == WorkerState::Releasing {
            return;
        }
        let shared = self.shared.upgrade();
        let mut facts = shared.as_ref().and_then(|s| s.facts().of(id));
        let linked = seen.linked == Some(true);
        let away = !linked || row.state != WorkerState::Running || row.unlinked_since.is_some();
        let turns = shared.as_ref().map(|s| &s.unit_supervision);
        // The message of a cut-off turn waits for what the listener says.
        let awaited = turns.is_some_and(|turns| turns.is_cut_off_untold(&row.unit));
        let status = match status {
            None if away || awaited || memory.status_age == 0 => self.status(id).await,
            read => read,
        };
        memory.status_age = (memory.status_age + 1) % STATUS_LOOKS;
        if facts.is_none() && status.is_none() {
            return;
        }
        let reported = facts.as_ref().map(|f| {
            let measured = &f.facts.measured;
            (measured.process_started_at, f.facts.worker.clone())
        });
        let mut in_force = None;
        if reported.is_some() && reported != memory.reported {
            in_force = self.values_of(&row.project).await;
            if let (None, Some(facts)) = (&in_force, &mut facts) {
                // It is judged by them, so it waits for a look that can read them.
                facts.facts.worker = WorkerReport::default();
            }
        }
        let judged = in_force.is_some();
        let tells = step(row, seen, &self.bounds).change == Some(Change::Unreachable);
        let in_turn = turns.is_some_and(|turns| turns.cuts_off_a_turn(&row.unit));
        let row = row.clone();
        let unit = row.unit.clone();
        let stored = self
            .db(move |coordination| {
                if let Some(facts) = &mut facts {
                    facts.facts.worker = facts
                        .facts
                        .worker
                        .masked(&coordination.tokens().files.mask());
                }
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
                let mut tell: Vec<Tell> = found
                    .tell
                    .iter()
                    .map(|f| tell(coordination, &row, f))
                    .collect();
                let spec = in_force.as_ref().map(Option::as_ref);
                tell.extend(spec.and_then(|spec| tell_script(coordination, &row, &found, spec)));
                let reports = spec.and_then(|spec| reports_of(&found.health.report, spec));
                let told_now = coordination
                    .worker_evidence
                    .record(&row, &found, &tell, reports.as_deref(), now)
                    .map_err(text)?;
                if reports.is_some() {
                    coordination.settings_seen.reported(&row.project);
                    coordination.messages_changed();
                }
                let env = coordination.queue_env();
                let messages = told_now.unwrap_or_default();
                if messages.is_empty() {
                    return Ok(None);
                }
                let pointers = super::messages::pointers_of(&env.message_env(), &messages);
                pointers.map(Some).map_err(told)
            })
            .await;
        if stored.is_ok() && judged {
            memory.reported = reported;
        }
        match stored {
            Ok(None) => {}
            Ok(Some(pointers)) => self.tell(pointers).await,
            Err(error) => {
                tracing::warn!(unit, %error, "worker pod: what it failed of was not stored");
            }
        }
    }

    /// What the cluster has for the workers of `project` now; `None` when that cannot be read.
    async fn values_of(&self, project: &str) -> Option<Option<WorkerSettingsSpec>> {
        let coordination = self.hands.coordination().ok()?;
        let values = Cluster::read(self, &coordination, project).await.values?;
        Some(values.map(|view| view.spec))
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
        if !of_unit
            || message.event_type.as_deref() != Some(CoordinatorEvent::WorkerInterrupted.as_str())
        {
            return false;
        }
        let body: Value = serde_json::from_str(&message.body).unwrap_or_default();
        body["reason"] == failure.kind.reason()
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
    body["reason"] = json!(failure.kind.reason());
    if let Some(limit) = &failure.limit {
        body["limit"] = json!(limit);
    }
    if let Some(code) = failure.exit_code {
        body["exit_code"] = json!(code);
    }
}

/// `worker_failed` for `failure` of `row`'s worker.
fn tell(coordination: &CoordinationService, row: &WorkerRecord, failure: &WorkerFailure) -> Tell {
    let same = format!(
        "{}:{}:{}:",
        CoordinatorEvent::WorkerFailed.as_str(),
        row.unit,
        failure.kind.reason()
    );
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
    let message: NewMessage = of_worker(row, &key, CoordinatorEvent::WorkerFailed, &subject, &body);
    Tell {
        message,
        unless: Unless::Unread(same),
    }
}

/// `worker_script_failed` when `found` has a failure of the script that is in force by `spec`: that
/// of an earlier one is over (FR-021).
fn tell_script(
    coordination: &CoordinationService,
    row: &WorkerRecord,
    found: &Found,
    spec: Option<&WorkerSettingsSpec>,
) -> Option<Tell> {
    let mut seen = found.sightings.iter();
    let failure = seen.find(|seen| seen.kind == EvidenceKind::ScriptFailed)?;
    let script = found.health.report.script.as_ref()?;
    if value_hash(&Setting::StartupScript, spec).as_ref() != Some(&script.hash) {
        return None;
    }
    let mut body = json!({
        "unit": row.unit,
        "task": row.task,
        "ref": ref_of(coordination, row),
        "result": script.result,
        "cause": format!("its start-up script {}", script.words()),
        "next": "the worker works all the same; get_worker_diagnostics has the end of the output, \
                 and propose_worker_setting changes startup_script",
    });
    if let Some(code) = script.exit_code {
        body["exit_code"] = json!(code);
    }
    let key = format!(
        "{}:{}:{}",
        CoordinatorEvent::WorkerScriptFailed.as_str(),
        row.unit,
        failure.source
    );
    let subject = "the start-up script of a worker failed";
    Some(Tell {
        message: of_worker(
            row,
            &key,
            CoordinatorEvent::WorkerScriptFailed,
            subject,
            &body,
        ),
        unless: Unless::ScriptTold(script.hash.clone()),
    })
}

/// The hash of the value of `setting` that a worker gets by `spec`.
pub(super) fn value_hash(setting: &Setting, spec: Option<&WorkerSettingsSpec>) -> Option<String> {
    let (value, _) = setting.usable(spec?)?;
    Some(sha256_hex(value.as_bytes()))
}

/// What `report` says of the values of `spec`; `None` for that of a worker with other ones.
fn reports_of(
    report: &WorkerReport,
    spec: Option<&WorkerSettingsSpec>,
) -> Option<Vec<SettingReport>> {
    if report.settings_source.as_ref()? != &source_hash(spec) {
        return None;
    }
    let script = report.script.clone().map(|script| SettingReport {
        setting: Setting::StartupScript.as_str().to_owned(),
        value_hash: script.hash.clone(),
        script: Some(script),
        because: None,
    });
    let others = report.not_in_effect.iter().flatten().filter_map(|other| {
        Some(SettingReport {
            setting: other.setting.clone(),
            value_hash: value_hash(&Setting::parse(&other.setting)?, spec)?,
            script: None,
            because: Some(other.because),
        })
    });
    Some(script.into_iter().chain(others).collect())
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
