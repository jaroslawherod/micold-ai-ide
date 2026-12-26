//! What a coordinator reads of the workers it started and of the values their projects have
//! (#2996, FR-001 to FR-004, FR-040): `get_worker_diagnostics` and `list_worker_settings`. Both
//! only read, and name no pod and no daemon.

use std::sync::Arc;
use std::time::Duration;

use micold_core::coordination::unit::StoredUnit;
use micold_core::coordination::worker_pod::{WorkerCause, WorkerRecord, WorkerState};
use micold_core::coordination::worker_settings_view::{
    in_session, name, size, untold, Project, Setting, SettingView,
};
use micold_core::coordination::worker_tuning::{
    cpu_of, cpu_value, memory_of, memory_value, EvidenceKind, EvidenceRecord, Health,
};
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::worker_settings::{effective_cpu, effective_memory};
use micold_core::fleet::daemon_instance::{
    DaemonInstanceStatus, DaemonTemplateSpec, WorkerSettingsSpec,
};
use micold_core::fleet::store::UnitStore;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::coordinator_calls::{
    args_of, authorize, display_name, internal, row_of, text_arg, CallRefusal, CallerRole,
    ProjectKey,
};
use super::worker_evidence::absence_from;
use super::worker_evidence_store::LastChanges;
use super::worker_pods::WorkerPods;
use crate::fleet::directory::LinkDirectory;
use crate::platform::runtime::Shared;
use crate::trackers::tokens::TokenService;
use crate::workspaces::projects_store::ProjectRow;

/// The tools that this file serves.
pub(super) const TOOLS: &[&str] = &["get_worker_diagnostics", "list_worker_settings"];

/// The most records of evidence in one answer, the newest first.
const EVIDENCE: usize = 50;

/// How long the cluster may take for an answer; what it did not say then is unknown.
const READ_LIMIT: Duration = Duration::from_secs(3);

/// Never measured, or not readable now.
const UNKNOWN: &str = "unknown";
/// Nobody can tell it in this installation, or of a worker without a pod of its own.
const UNAVAILABLE: &str = "unavailable";

/// Serve `tool`, one of [`TOOLS`], for `caller`; `rows` are the registry's projects.
pub(super) async fn answer(
    shared: &Shared,
    tokens: Arc<TokenService>,
    directory: Arc<dyn LinkDirectory>,
    caller: CallerRole,
    rows: Vec<ProjectRow>,
    tool: &str,
    args: &str,
) -> Result<String, CoordinatorCallError> {
    let CallerRole::Coordinator(id) = &caller else {
        return Err(CallRefusal::Role("worker_queue").into());
    };
    let args = args_of(args)?;
    let answer = if tool == "get_worker_diagnostics" {
        let unit = text_arg(&args, "unit")?.to_owned();
        let coordinator = id.as_str().to_owned();
        diagnostics(shared, &tokens, &*directory, rows, coordinator, unit).await?
    } else {
        let project = text_arg(&args, "project")?.to_owned();
        settings(&tokens, caller, rows, project).await?
    };
    blocking(&tokens, move |tokens| {
        Ok(tokens.files.mask().apply_to(answer).to_string())
    })
    .await
}

async fn blocking<T: Send + 'static>(
    tokens: &Arc<TokenService>,
    work: impl FnOnce(&TokenService) -> Result<T, CoordinatorCallError> + Send + 'static,
) -> Result<T, CoordinatorCallError> {
    let tokens = Arc::clone(tokens);
    tokio::task::spawn_blocking(move || work(&tokens))
        .await
        .map_err(internal)?
}

/// What the cluster says of a project's sizes; `None` for what could not be read.
struct Cluster {
    template: Option<DaemonTemplateSpec>,
    values: Option<Option<WorkerSettingsSpec>>,
}

impl Cluster {
    /// Nothing of it was read.
    const NOTHING: Self = Self {
        template: None,
        values: None,
    };

    async fn read(pods: &WorkerPods, tokens: &TokenService, project: &str) -> Self {
        let template = &pods.hands.template;
        let name = tokens.worker_pods.settings_name(project);
        let (spec, values) = tokio::join!(
            in_time("template", template.api.get(&template.name)),
            in_time("values", template.settings.get(&name)),
        );
        Self {
            // One that is refused makes no pods, so its sizes are in force nowhere.
            template: spec.flatten().filter(|spec| spec.refusal().is_none()),
            values: values.map(|view| view.map(|view| view.spec)),
        }
    }

    /// The setting `which`, a size, for a pod that has `running`; `not_read` stands for a value
    /// that nobody told.
    fn size(
        &self,
        which: Setting,
        running: Option<&str>,
        changes: &LastChanges,
        not_read: &str,
    ) -> SettingView {
        let (Some(template), Some(values)) = (&self.template, &self.values) else {
            return untold(which, running.unwrap_or(not_read));
        };
        let worker = &template.roles.worker;
        let limits = template.limits();
        let (now, of_template, allowed) = match which {
            Setting::Memory => (
                effective_memory(values.as_ref(), template),
                worker.memory_bytes(),
                limits.memory,
            ),
            _ => (
                effective_cpu(values.as_ref(), template),
                worker.cpu_milli().map(u64::from),
                limits.cpu,
            ),
        };
        let (Some(now), Some(of_template)) = (now, of_template) else {
            return untold(which, running.unwrap_or(not_read));
        };
        let project = self.project(changes, which);
        size(which, running, &now, of_template, project, allowed)
    }

    fn project<'a>(&'a self, changes: &'a LastChanges, which: Setting) -> Project<'a> {
        Project {
            spec: self.values.as_ref().and_then(Option::as_ref),
            last: changes.get(which.as_str()),
        }
    }
}

/// `read` when it came in time; its error is the log's.
async fn in_time<T>(
    what: &str,
    read: impl std::future::Future<Output = Result<T, String>>,
) -> Option<T> {
    let read = tokio::time::timeout(READ_LIMIT, read).await;
    let error = match read {
        Ok(Ok(read)) => return Some(read),
        Ok(Err(error)) => error,
        Err(_) => "the cluster did not answer in time".to_owned(),
    };
    tracing::warn!(what, %error, "worker diagnostics: not read");
    None
}

/// What the store has of the worker that a coordinator named.
struct Known {
    unit: Option<StoredUnit>,
    /// Its row, with what that keeps of its size and failures; `None` for one on a daemon that
    /// others share.
    pod: Option<(WorkerRecord, Health)>,
    changes: LastChanges,
}

/// The worker of `coordinator` that `named` names. Without a pod of its own it is over with its
/// unit; one that has a pod is there until that is released.
fn known(
    tokens: &TokenService,
    rows: &[ProjectRow],
    coordinator: &str,
    named: &str,
) -> Result<Known, CoordinatorCallError> {
    let units = tokens.units.units().map_err(internal)?;
    if let Some(row) = super::worker_calls::named(tokens, rows, coordinator, named)? {
        let health = tokens.worker_evidence.health(&row.unit);
        let health = health.map_err(internal)?.ok_or(CallRefusal::NotFound)?;
        let changes = tokens.worker_evidence.last_changes(&row.project);
        return Ok(Known {
            unit: units
                .into_iter()
                .find(|unit| unit.record.id.as_str() == row.unit),
            changes: changes.map_err(internal)?,
            pod: Some((row, health)),
        });
    }
    let is_it = super::worker_calls::names_unit(rows, named);
    let unit = units.into_iter().find(|unit| {
        let live = unit.record.state == micold_core::coordination::unit::UnitState::Running;
        live && unit.record.coordinator.as_str() == coordinator && is_it(unit)
    });
    Ok(Known {
        unit: Some(unit.ok_or(CallRefusal::NotFound)?),
        pod: None,
        changes: LastChanges::new(),
    })
}

fn or(value: Option<impl Into<Value>>, word: &str) -> Value {
    value.map_or_else(|| word.into(), Into::into)
}

async fn diagnostics(
    shared: &Shared,
    tokens: &Arc<TokenService>,
    directory: &dyn LinkDirectory,
    rows: Vec<ProjectRow>,
    coordinator: String,
    named: String,
) -> Result<Value, CoordinatorCallError> {
    let of = coordinator.clone();
    let known = blocking(tokens, move |tokens| known(tokens, &rows, &of, &named)).await?;
    let mut cluster = Cluster::NOTHING;
    let mut status = None;
    if let (Some((row, _)), Some(pods)) = (&known.pod, tokens.worker_service()) {
        let of_instance = async {
            let id = instance_name(row.instance.as_deref()?);
            let instances = &pods.hands.template.instances;
            in_time("status", instances.get(&id)).await??.status
        };
        (cluster, status) = tokio::join!(Cluster::read(pods, tokens, &row.project), of_instance);
    }
    let snapshot = directory.list().await;
    let facts = known.pod.as_ref().and_then(|(row, _)| {
        let facts = shared.facts().of(row.instance.as_deref()?)?;
        let at = i64::try_from(facts.wall_secs).unwrap_or(i64::MAX);
        Some((facts.facts, at))
    });
    blocking(tokens, move |tokens| {
        let row = known.pod.as_ref().map(|(row, _)| row);
        let env = tokens.queue_env();
        let does =
            super::worker_state::of_unit(&env, &coordinator, &snapshot, known.unit.as_ref(), row)?;
        let session = known.unit.as_ref().and_then(|unit| {
            let id = unit.session_id.as_deref()?;
            snapshot.sessions.iter().find(|session| session.id == id)
        });
        let picks = session.map(|s| (s.model.clone(), s.effort.clone()));
        let picks = picks.or_else(|| row.map(|row| row.session.picks.to_stored()));
        let (model, effort) = picks.unzip();
        let word = if known.pod.is_some() {
            UNKNOWN
        } else {
            UNAVAILABLE
        };
        let in_session = |which, chosen: &Option<Option<String>>| match chosen {
            Some(chosen) => in_session(which, chosen.as_deref()),
            None => untold(which, UNKNOWN),
        };
        let health = known.pod.as_ref().map(|(_, health)| health.clone());
        let mut health = health.unwrap_or_default();
        if let Some((facts, at)) = &facts {
            health = health.with_report(facts, *at);
        }
        let (memory, cpu) = running(row, status.as_ref(), &health);
        let settings = [
            cluster.size(Setting::Memory, memory.as_deref(), &known.changes, word),
            cluster.size(Setting::Cpu, cpu.as_deref(), &known.changes, word),
            in_session(Setting::Model, &model),
            in_session(Setting::Effort, &effort),
        ];
        let (last, m) = (&health.measurements, &health.measurements.measured);
        let mib = |mib: Option<u64>| or(mib.map(memory_value), word);
        let milli = |milli: Option<u64>| or(milli.map(cpu_value), word);
        let id = row.map(|row| row.unit.clone());
        let id = id.or_else(|| Some(known.unit.as_ref()?.record.id.as_str().to_owned()));
        let mut answer = json!({
            "unit": id,
            "status": does,
            "restarts": or(status.as_ref().and_then(|status| status.restarts), word),
            "memory": {
                "now": mib(last.memory_mib),
                "peak": mib(health.memory_peak_mib),
                "peak_at": or(health.memory_peak_at, word),
                "limit": mib(last.memory_limit_mib),
                "at": or(last.at, word),
            },
            "cpu": {
                "use": milli(m.cpu_use_milli),
                "limit": milli(m.cpu_limit_milli),
                "at": or(last.at, word),
            },
            "disk_free": mib(m.disk_free_mib),
            "settings": settings,
        });
        if let Some(over) = row.and_then(|row| row.over) {
            answer["over"] = over.as_str().into();
        }
        if let Some(failure) = row.and_then(|row| last_failure(row, &health)) {
            answer["last_failure"] = failure;
        }
        Ok(answer)
    })
    .await
}

/// The memory and the processor that the pod of `row`'s worker has. A pod that is not up yet gets
/// what the cluster has now, so it has none to tell apart from that.
fn running(
    row: Option<&WorkerRecord>,
    status: Option<&DaemonInstanceStatus>,
    health: &Health,
) -> (Option<String>, Option<String>) {
    if let Some(applied) = status.and_then(|status| status.applied.as_ref()) {
        return (memory_of(&applied.memory), cpu_of(&applied.cpu));
    }
    if row.is_none_or(|row| row.state == WorkerState::Starting) {
        return (None, None);
    }
    let measured = &health.measurements;
    let memory = measured.memory_limit_mib.map(memory_value);
    let cpu = measured.measured.cpu_limit_milli.map(cpu_value);
    let unknown = || Some(UNKNOWN.to_owned());
    (memory.or_else(unknown), cpu.or_else(unknown))
}

/// The last failure of `row`'s worker: that of its `health`, unless a later one is without a known
/// reason, or is one of its start.
fn last_failure(row: &WorkerRecord, health: &Health) -> Option<Value> {
    let known = health.failure.as_ref();
    let nobody_knows = |since: i64| known.is_none_or(|failure| failure.at < absence_from(since));
    if row.state == WorkerState::Unreachable {
        if let Some(since) = row.unlinked_since.filter(|since| nobody_knows(*since)) {
            let kind = EvidenceKind::Unknown.as_str();
            let cause = "its pod does not answer";
            return Some(json!({ "reason": kind, "cause": cause, "at": since }));
        }
    }
    // Of an attempt whose own cause, a clone's for example, is in no report of its pod.
    let attempt = row.attempts.checked_sub(1);
    let of_start = (row.state == WorkerState::Starting && row.cause.is_some())
        .then_some(attempt)
        .flatten()
        .filter(|attempt| known.is_none_or(|failure| failure.attempt != *attempt));
    if of_start.is_some() {
        let kind = match row.cause.as_deref().and_then(WorkerCause::parse) {
            Some(WorkerCause::NoPlace | WorkerCause::NoNode | WorkerCause::Quota) => {
                EvidenceKind::NoRoom
            }
            _ => EvidenceKind::CouldNotStart,
        };
        return Some(json!({
            "reason": kind.as_str(),
            "cause": row.cause_detail,
            "at": UNKNOWN,
        }));
    }
    let failure = known?;
    let mut said = json!({
        "reason": failure.kind.as_str(),
        "cause": failure.detail(),
        "at": failure.at,
    });
    if let Some(code) = failure.exit_code {
        said["exit_code"] = code.into();
    }
    Some(said)
}

async fn settings(
    tokens: &Arc<TokenService>,
    caller: CallerRole,
    rows: Vec<ProjectRow>,
    named: String,
) -> Result<Value, CoordinatorCallError> {
    let (project, coordinator, changes, evidence) = blocking(tokens, move |tokens| {
        let row = row_of(&rows, &named);
        let key = row.map_or_else(
            || ProjectKey {
                identity: named.clone(),
                name: named.clone(),
            },
            |row| ProjectKey {
                identity: row.identity.clone(),
                name: display_name(&row.identity, &row.name),
            },
        );
        let stores = &*tokens.coordinators;
        let record = authorize(stores, &caller, "list_worker_settings", &key)?;
        let store = &tokens.worker_evidence;
        let changes = store.last_changes(&key.identity).map_err(internal)?;
        let evidence = store.of_project(&key.identity, tokens.now());
        let evidence = evidence.map_err(internal)?;
        Ok((key, record.id.as_str().to_owned(), changes, evidence))
    })
    .await?;
    let (cluster, word) = match tokens.worker_service() {
        Some(pods) => {
            let read = Cluster::read(pods, tokens, &project.identity).await;
            (read, UNKNOWN)
        }
        None => (Cluster::NOTHING, UNAVAILABLE),
    };
    let named = |which| match (&cluster.values, word) {
        (None, UNKNOWN) => untold(which, UNKNOWN),
        _ => name(which, cluster.project(&changes, which)),
    };
    let settings = [
        cluster.size(Setting::Memory, None, &changes, word),
        cluster.size(Setting::Cpu, None, &changes, word),
        named(Setting::Model),
        named(Setting::Effort),
    ];
    let limits = cluster.template.as_ref().map(|template| {
        let limits = template.limits();
        json!({ "memory": limits.memory, "cpu": limits.cpu })
    });
    let shown = evidence.iter().take(EVIDENCE);
    let shown: Vec<Value> = shown
        .map(|record| of_record(record, &coordinator))
        .collect();
    let mut answer = json!({
        "project": project.name,
        "settings": settings,
        "limits": or(limits, word),
        "evidence": shown,
        // M5 and M6 of #2996 fill these.
        "proposals": [],
        "changes": [],
    });
    if evidence.len() > EVIDENCE {
        answer["older_evidence"] = (evidence.len() - EVIDENCE).into();
    }
    Ok(answer)
}

/// `record` for `coordinator`: that of another one's worker says only what FR-040 lists.
fn of_record(record: &EvidenceRecord, coordinator: &str) -> Value {
    let last = &record.last;
    let mut said = json!({
        "id": record.id,
        "kind": last.kind.as_str(),
        "measured": last.measured,
        "value_in_force": last.value_in_force,
        "task": record.task,
        "count": record.count,
        "first_at": record.first_at,
        "last_at": last.at,
    });
    if let Some(code) = last.exit_code {
        said["exit_code"] = code.into();
    }
    if record.coordinator == coordinator {
        said["unit"] = record.unit.clone().into();
    }
    said
}
