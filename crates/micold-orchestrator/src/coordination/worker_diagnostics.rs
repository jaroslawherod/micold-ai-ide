//! What a coordinator reads of the workers it started and of the values their projects have
//! (#2996, FR-001 to FR-004, FR-040): `get_worker_diagnostics` and `list_worker_settings`. Both
//! only read, and name no pod and no daemon.

use std::sync::Arc;
use std::time::Duration;

use micold_core::coordination::unit::StoredUnit;
use micold_core::coordination::worker_pod::{WorkerCause, WorkerRecord, WorkerState};
use micold_core::coordination::worker_resize::{
    answer as resize_answer, Answer, HeldSeen, Resize, SizesSeen,
};
use micold_core::coordination::worker_settings_view::{
    in_session, name, size, texts, untold, Project, Setting, SettingView, Source, UNKNOWN,
};
use micold_core::coordination::worker_tuning::proposal::Cited;
use micold_core::coordination::worker_tuning::{
    cpu_of, cpu_value, memory_of, memory_value, EvidenceKind, EvidenceRecord, Health, WorkerFailure,
};
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::worker_settings::{
    effective_cpu, effective_memory, effective_request, source_hash,
};
use micold_core::fleet::daemon_instance::{
    DaemonInstanceStatus, DaemonTemplateSpec, WorkerSettingsSpec,
};
use micold_core::fleet::store::UnitStore;
use micold_core::fleet::worker_report::WorkerReport;
use micold_core::platform::client_api::worker_tuning::ScriptRun;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::coordinator_calls::{
    args_of, authorize, display_name, internal, text_arg, CallRefusal, CallerRole, ProjectKey,
};
use super::daemons::ListSessions;
use super::placing::row_of;
use super::worker_evidence::{absence_from, value_hash};
use super::worker_evidence_store::{LastChanges, SettingReport, SettingReports};
use super::worker_pods::{cause_text, WorkerPods};
use crate::coordination::service::CoordinationService;
use crate::fleet::provisioning::worker_settings::SettingsView;
use crate::platform::runtime::Shared;
use crate::workspaces::projects_store::ProjectRow;

/// The tools that this file serves.
pub(super) const TOOLS: &[&str] = &["get_worker_diagnostics", "list_worker_settings"];

/// The most records of evidence in one answer, the newest first.
const EVIDENCE: usize = 50;

/// How long the cluster may take for an answer; what it did not say then is unknown.
const READ_LIMIT: Duration = Duration::from_secs(3);

/// Nobody can tell it in this installation, or of a worker without a pod of its own.
const UNAVAILABLE: &str = "unavailable";

/// Serve `tool`, one of [`TOOLS`], for `caller`; `rows` are the registry's projects.
pub(super) async fn answer(
    shared: &Shared,
    coordination: Arc<CoordinationService>,
    directory: Arc<dyn ListSessions>,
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
        diagnostics(shared, &coordination, &*directory, rows, coordinator, unit).await?
    } else {
        let project = text_arg(&args, "project")?.to_owned();
        let before = args.get("before").and_then(Value::as_str);
        settings(
            &coordination,
            caller,
            rows,
            project,
            before.map(str::to_owned),
        )
        .await?
    };
    blocking(&coordination, move |coordination| {
        Ok(coordination
            .tokens()
            .files
            .mask()
            .apply_to(answer)
            .to_string())
    })
    .await
}

pub(super) async fn blocking<T: Send + 'static>(
    coordination: &Arc<CoordinationService>,
    work: impl FnOnce(&CoordinationService) -> Result<T, CoordinatorCallError> + Send + 'static,
) -> Result<T, CoordinatorCallError> {
    let coordination = Arc::clone(coordination);
    tokio::task::spawn_blocking(move || work(&coordination))
        .await
        .map_err(internal)?
}

/// What the cluster says of a project's sizes; `None` for what could not be read.
pub(super) struct Cluster {
    pub(super) template: Option<DaemonTemplateSpec>,
    pub(super) values: Option<Option<SettingsView>>,
}

impl Cluster {
    /// Nothing of it was read.
    pub(super) const NOTHING: Self = Self {
        template: None,
        values: None,
    };

    pub(super) async fn read(
        pods: &WorkerPods,
        coordination: &CoordinationService,
        project: &str,
    ) -> Self {
        let template = &pods.hands.template;
        let name = coordination.worker_pods.settings_name(project);
        let (spec, values) = tokio::join!(
            in_time("template", template.api.get(&template.name)),
            in_time("values", template.settings.get(&name)),
        );
        let read = Self {
            // One that is refused makes no pods, so its sizes are in force nowhere.
            template: spec.flatten().filter(|spec| spec.refusal().is_none()),
            values,
        };
        if let (Some(template), Some(_)) = (&read.template, &read.values) {
            if coordination
                .settings_seen
                .note(project, read.spec(), template)
            {
                coordination.messages_changed();
            }
        }
        read
    }

    /// The project's values; `None` when it has none or they were not read.
    pub(super) fn spec(&self) -> Option<&WorkerSettingsSpec> {
        self.values.as_ref()?.as_ref().map(|view| &view.spec)
    }

    /// The setting `which`, a size, for a pod of the size `pod`; `not_read` stands for a value that
    /// nobody told.
    fn size(
        &self,
        which: &Setting,
        pod: &Running,
        changes: &LastChanges,
        not_read: &str,
    ) -> SettingView {
        let running = match which {
            Setting::Memory => &pod.memory,
            Setting::MemoryRequest => &pod.request,
            _ => &pod.cpu,
        };
        let running = running.as_deref();
        let (Some(template), Some(_)) = (&self.template, &self.values) else {
            return untold(which, running.unwrap_or(not_read));
        };
        let worker = &template.roles.worker;
        let limits = template.limits();
        let (now, of_template, allowed) = match which {
            Setting::Memory => (
                effective_memory(self.spec(), template),
                worker.memory_limit_bytes(),
                limits.memory,
            ),
            Setting::MemoryRequest => (
                effective_request(self.spec(), template),
                worker.memory_bytes(),
                limits.memory,
            ),
            _ => (
                effective_cpu(self.spec(), template),
                worker.cpu_limit_milli().map(u64::from),
                limits.cpu,
            ),
        };
        let (Some(now), Some(of_template)) = (now, of_template) else {
            return untold(which, running.unwrap_or(not_read));
        };
        let project = self.project(changes, which);
        let follows = *which == Setting::MemoryRequest && pod.request == pod.memory;
        size(which, running, &now, of_template, project, allowed, follows)
    }

    /// The texts and the variables that the worker of `row` was made with, as far as its `report`
    /// tells that; what the project has now waits for its next pod else.
    fn texts_of(
        &self,
        row: Option<&WorkerRecord>,
        report: &WorkerReport,
        changes: &LastChanges,
    ) -> Vec<SettingView> {
        let Some(row) = row else { return Vec::new() };
        if self.values.is_none() {
            return vec![untold(&Setting::StartupScript, UNKNOWN)];
        }
        let next = row.state == WorkerState::Starting && report.settings_source.is_none();
        let has_all = next || report.settings_source == Some(source_hash(self.spec()));
        let script = report.script.as_ref().map(|script| &script.hash);
        let mut all = texts(self.spec(), changes);
        for view in &mut all {
            let Some(setting) = Setting::parse(&view.setting) else {
                continue;
            };
            let is_script = setting == Setting::StartupScript;
            let ran = is_script
                && script.is_some()
                && script == value_hash(&setting, self.spec()).as_ref();
            if !has_all && !ran {
                let waits = std::mem::replace(view, untold(&setting, UNKNOWN));
                view.waiting_value = Some(waits.value);
                continue;
            }
            let mut out = report.not_in_effect.iter().flatten();
            if let Some(out) = out.find(|out| out.setting == view.setting) {
                view.is_out(out.because, &row.project);
            }
        }
        all
    }

    fn project<'a>(&'a self, changes: &'a LastChanges, which: &Setting) -> Project<'a> {
        Project {
            spec: self.spec(),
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
    coordination: &CoordinationService,
    rows: &[ProjectRow],
    coordinator: &str,
    named: &str,
) -> Result<Known, CoordinatorCallError> {
    let row = super::worker_calls::named(coordination, rows, coordinator, named)?;
    // After the row: one that starts and has no unit in between would be a start that failed.
    let units = coordination.units.units().map_err(internal)?;
    if let Some(row) = row {
        let health = coordination.worker_evidence.health(&row.unit);
        let health = health.map_err(internal)?.ok_or(CallRefusal::NotFound)?;
        let changes = coordination.worker_evidence.last_changes(&row.project);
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
    coordination: &Arc<CoordinationService>,
    directory: &dyn ListSessions,
    rows: Vec<ProjectRow>,
    coordinator: String,
    named: String,
) -> Result<Value, CoordinatorCallError> {
    let of = coordinator.clone();
    let known = blocking(coordination, move |coordination| {
        known(coordination, &rows, &of, &named)
    })
    .await?;
    let mut cluster = Cluster::NOTHING;
    let mut status = None;
    if let (Some((row, _)), Some(pods)) = (&known.pod, coordination.worker_service()) {
        let of_instance = async {
            let id = instance_name(row.instance.as_deref()?);
            let instances = &pods.hands.template.instances;
            in_time("status", instances.get(&id)).await??.status
        };
        (cluster, status) =
            tokio::join!(Cluster::read(pods, coordination, &row.project), of_instance);
    }
    let snapshot = directory.list().await;
    let facts = known.pod.as_ref().and_then(|(row, _)| {
        let facts = shared.facts().of(row.instance.as_deref()?)?;
        let at = i64::try_from(facts.wall_secs).unwrap_or(i64::MAX);
        Some((facts.facts, at))
    });
    blocking(coordination, move |coordination| {
        let row = known.pod.as_ref().map(|(row, _)| row);
        let env = coordination.queue_env();
        let does =
            super::worker_state::of_unit(&env, &coordinator, &snapshot, known.unit.as_ref(), row)?;
        let session = known.unit.as_ref().and_then(|unit| {
            let id = unit.session_id.as_deref()?;
            snapshot.sessions.iter().find(|session| session.id == id)
        });
        let picks = session.map(|s| (s.model.clone(), s.effort.clone()));
        let started = row.map(|row| (row.session.picks.to_stored(), row.session.of_project));
        let picks = picks.or_else(|| Some(started.as_ref()?.0.clone()));
        let (model, effort) = picks.unzip();
        // One that a user chose in the session since is not the project's.
        let of_project = started.map_or((false, false), |(at_start, of)| {
            let same = |now: &Option<Option<String>>, then| now.as_ref() == Some(then);
            (
                of.model && same(&model, &at_start.0),
                of.effort && same(&effort, &at_start.1),
            )
        });
        let word = if known.pod.is_some() {
            UNKNOWN
        } else {
            UNAVAILABLE
        };
        let in_session = |which, chosen: &Option<Option<String>>, of_project: bool| match chosen {
            Some(chosen) => {
                let view = in_session(which, chosen.as_deref());
                let source = of_project.then_some(Source::Project).or(view.source);
                SettingView { source, ..view }
            }
            None => untold(which, UNKNOWN),
        };
        let health = known.pod.as_ref().map(|(_, health)| health.clone());
        let mut health = health.unwrap_or_default();
        if let Some((facts, at)) = &facts {
            health = health.with_report(facts, *at);
        }
        let pod = running(row, status.as_ref(), &health);
        let settings = [
            cluster.size(&Setting::Memory, &pod, &known.changes, word),
            cluster.size(&Setting::MemoryRequest, &pod, &known.changes, word),
            cluster.size(&Setting::Cpu, &pod, &known.changes, word),
            in_session(&Setting::Model, &model, of_project.0),
            in_session(&Setting::Effort, &effort, of_project.1),
        ];
        let texts = cluster.texts_of(row, &health.report, &known.changes);
        let settings: Vec<_> = settings.into_iter().chain(texts).collect();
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
                "request": or(pod.request, word),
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
        if let Some(script) = &health.report.script {
            answer["startup_script"] = json!(ScriptRun::from(script));
        }
        if let Some(over) = row.and_then(|row| row.over) {
            answer["over"] = over.as_str().into();
        }
        if let Some(row) = row {
            if let (Some(memory), Some(cpu)) = (&row.resize_memory, &row.resize_cpu) {
                if row.waits_for_room() {
                    answer["waiting_for_room"] = json!({ "memory": memory, "cpu": cpu });
                } else {
                    answer["resize_memory"] = memory.as_str().into();
                    answer["resize_cpu"] = cpu.as_str().into();
                }
            }
            if row.resize == Resize::Held {
                let sizes = SizesSeen::of(cluster.in_force(), false, status.as_ref());
                let sizes = SizesSeen {
                    limit_mib: last.memory_limit_mib,
                    ..sizes
                };
                let held = HeldSeen {
                    starts: facts.and_then(|(facts, _)| facts.measured.pod_starts),
                };
                // One that may go on or is replaced is not held any more a moment later.
                if let Answer::Wait(because) = resize_answer(held, Some(&sizes)) {
                    answer["resume_held"] = json!({ "because": because.words() });
                }
            }
        }
        if let Some(failure) = row.and_then(|row| last_failure(row, &health)) {
            answer["last_failure"] = failure;
        }
        Ok(answer)
    })
    .await
}

/// What the pod of a worker has, each as evidence names it: [`UNKNOWN`] when nobody can tell it, `None`
/// for a pod that is not up yet.
#[derive(Debug, Default, PartialEq)]
struct Running {
    /// The memory limit.
    memory: Option<String>,
    /// The memory request.
    request: Option<String>,
    cpu: Option<String>,
}

/// The size that the pod of `row`'s worker has. A pod that is not up yet gets what the cluster has
/// now, so it has none to tell apart from that.
fn running(
    row: Option<&WorkerRecord>,
    status: Option<&DaemonInstanceStatus>,
    health: &Health,
) -> Running {
    let unknown = || Some(UNKNOWN.to_owned());
    if let Some(applied) = status.and_then(|status| status.applied.as_ref()) {
        let request = applied.memory_request.as_ref().unwrap_or(&applied.memory);
        return Running {
            memory: memory_of(&applied.memory).or_else(unknown),
            request: memory_of(request).or_else(unknown),
            cpu: cpu_of(&applied.cpu).or_else(unknown),
        };
    }
    if row.is_none_or(|row| row.state == WorkerState::Starting) {
        return Running::default();
    }
    let measured = &health.measurements;
    let limit = measured.memory_limit_mib;
    let cpu = measured.measured.cpu_limit_milli.map(cpu_value);
    Running {
        memory: limit.map(memory_value).or_else(unknown),
        request: measured
            .request_beside(limit)
            .map(memory_value)
            .or_else(unknown),
        cpu: cpu.or_else(unknown),
    }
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
    if let Some(kind) = of_start(row, known) {
        return Some(json!({
            "reason": kind.as_str(),
            "cause": cause_text(row),
            "at": UNKNOWN,
        }));
    }
    let failure = known?;
    let mut said = json!({
        "reason": failure.kind.reason(),
        "cause": failure.detail(),
        "at": failure.at,
    });
    if let Some(code) = failure.exit_code {
        said["exit_code"] = code.into();
    }
    Some(said)
}

/// What the cause in `row` is, when it is of a start and later than the `known` failure: of an
/// attempt after that one, or of the clone in the pod that came up in the end.
fn of_start(row: &WorkerRecord, known: Option<&WorkerFailure>) -> Option<EvidenceKind> {
    use WorkerCause as C;
    let ended = row.state == WorkerState::Releasing && row.running_since.is_none();
    if row.state != WorkerState::Starting && !ended {
        return None;
    }
    let cause = WorkerCause::parse(row.cause.as_deref()?)?;
    let kind = match cause {
        C::NoPlace | C::NoNode | C::Quota => EvidenceKind::NoRoom,
        _ => EvidenceKind::CouldNotStart,
    };
    let of_clone = matches!(
        cause,
        C::CloneBrokenOff | C::CloneTimeout | C::CloneRefused | C::RepositoryEmpty
    );
    // A wait and what ends a start at once count no attempt.
    let uncounted = matches!(
        cause,
        C::NoPlace
            | C::NoNode
            | C::Quota
            | C::ListenerNotRunning
            | C::CloneRefused
            | C::RepositoryEmpty
            | C::NoTemplate
            | C::RetentionKeep
    );
    let attempt = row.attempts.saturating_sub(u32::from(!uncounted));
    let is_later = known.is_none_or(|known| {
        let of_pod = matches!(
            known.kind,
            EvidenceKind::NoRoom | EvidenceKind::CouldNotStart
        );
        known.attempt < attempt
            || known.attempt == attempt && of_pod && (of_clone || known.kind != kind)
    });
    is_later.then_some(kind)
}

/// What stands for a value that nobody tells: whether somebody could.
fn no_word(coordination: &CoordinationService) -> &'static str {
    match coordination.worker_service() {
        Some(_) => UNKNOWN,
        None => UNAVAILABLE,
    }
}

/// What the next workers of `project` get, whose newest changes are `last` and whose workers told
/// `reports`, and what the cluster says of it.
pub(super) async fn project_settings(
    coordination: &CoordinationService,
    project: &str,
    last: &LastChanges,
    reports: &SettingReports,
) -> (Cluster, Vec<SettingView>) {
    let word = no_word(coordination);
    let cluster = match coordination.worker_service() {
        Some(pods) => Cluster::read(pods, coordination, project).await,
        None => Cluster::NOTHING,
    };
    let named = |which: &Setting| match (&cluster.values, word) {
        (None, UNKNOWN) => untold(which, UNKNOWN),
        _ => name(which, cluster.project(last, which)),
    };
    let no_pod = Running::default();
    let mut settings = vec![
        cluster.size(&Setting::Memory, &no_pod, last, word),
        cluster.size(&Setting::MemoryRequest, &no_pod, last, word),
        cluster.size(&Setting::Cpu, &no_pod, last, word),
        named(&Setting::Model),
        named(&Setting::Effort),
    ];
    match (&cluster.values, word) {
        (Some(_), _) => settings.extend(texts(cluster.spec(), last)),
        (None, word) => settings.push(untold(&Setting::StartupScript, word)),
    }
    for view in &mut settings {
        let of = Setting::parse(&view.setting);
        // One about a value of before is over, whoever changed it.
        let is_its = |report: &&SettingReport| {
            of.as_ref()
                .and_then(|of| value_hash(of, cluster.spec()))
                .as_ref()
                == Some(&report.value_hash)
        };
        let Some(report) = reports.get(&view.setting).filter(is_its) else {
            continue;
        };
        view.script = report.script.as_ref().map(Into::into);
        if let Some(because) = report.because {
            view.is_out(because, project);
        }
    }
    (cluster, settings)
}

async fn settings(
    coordination: &Arc<CoordinationService>,
    caller: CallerRole,
    rows: Vec<ProjectRow>,
    named: String,
    before: Option<String>,
) -> Result<Value, CoordinatorCallError> {
    let (project, open, coordinator, (last, reports), evidence, page) =
        blocking(coordination, move |coordination| {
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
            let stores = &*coordination.coordinators;
            let record = authorize(stores, &caller, "list_worker_settings", &key)?;
            let store = &coordination.worker_evidence;
            let last = store.last_changes(&key.identity).map_err(internal)?;
            let reports = store.reports(&key.identity).map_err(internal)?;
            let evidence = store.of_project(&key.identity, coordination.now());
            let evidence = evidence.map_err(internal)?;
            let id = record.id.as_str().to_owned();
            let proposals = coordination.worker_proposals.of_project(&key.identity);
            let open = super::worker_proposals::listed(&proposals.map_err(internal)?, &id);
            let page =
                super::worker_settings::page(coordination, &key.identity, before.as_deref())?;
            Ok((key, open, id, (last, reports), evidence, page))
        })
        .await?;
    let (cluster, settings) =
        project_settings(coordination, &project.identity, &last, &reports).await;
    let word = no_word(coordination);
    let limits = cluster.template.as_ref().map(|template| {
        let limits = template.limits();
        json!({ "memory": limits.memory, "cpu": limits.cpu })
    });
    let shown = evidence.iter().take(EVIDENCE);
    let shown: Vec<Value> = shown
        .map(|record| of_record(record, &coordinator))
        .collect();
    let mut changes = super::worker_settings::listed(page.0, &cluster);
    for change in &mut changes {
        for value in [&mut change.old_value, &mut change.new_value] {
            *value = text_named(&change.setting, value.take());
        }
    }
    let mut answer = json!({
        "project": project.name,
        "settings": settings,
        "limits": or(limits, word),
        "evidence": shown,
        "proposals": open,
        "changes": changes,
        "more_changes": page.1,
    });
    if evidence.len() > EVIDENCE {
        answer["older_evidence"] = (evidence.len() - EVIDENCE).into();
    }
    Ok(answer)
}

/// `value` of `setting` in a list for a coordinator: a long text by its size, since a page of them would
/// be megabytes; the one in force is whole in the settings.
pub(super) fn text_named(setting: &str, value: Option<String>) -> Option<String> {
    match Setting::parse(setting).filter(Setting::is_long) {
        Some(setting) => value.map(|value| setting.in_words(Some(&value))),
        None => value,
    }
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
    if let Some(request) = Cited::from(record).request_in_force {
        said["request_in_force"] = request.into();
    }
    if let Some(code) = last.exit_code {
        said["exit_code"] = code.into();
    }
    if record.coordinator == coordinator {
        said["unit"] = record.unit.clone().into();
    }
    said
}

#[cfg(test)]
mod tests {
    use micold_core::coordination::coordinator::WorkerSession;
    use micold_core::coordination::worker_pod::{Accepted, Over};
    use micold_core::fleet::daemon_instance::Reason;

    use super::*;

    /// A worker that starts, whose start failed `attempts` times, the last time of `cause`.
    fn starts(attempts: u32, cause: Option<WorkerCause>) -> WorkerRecord {
        let start = Accepted {
            unit: "u".into(),
            coordinator: "c".into(),
            project: "p".into(),
            branch: "b".into(),
            worktree: "w".into(),
            task: None,
            start_id: "s".into(),
            has_prompt: false,
            session: WorkerSession::default(),
        };
        WorkerRecord {
            attempts,
            cause: cause.map(|cause| cause.key().to_owned()),
            ..WorkerRecord::accepted(start, 1)
        }
    }

    fn failed(kind: EvidenceKind, attempt: u32) -> Health {
        Health {
            failure: Some(WorkerFailure {
                kind,
                at: 9,
                limit: None,
                exit_code: None,
                source: "x".into(),
                attempt,
                told: false,
                why: (kind == EvidenceKind::CouldNotStart).then_some(Reason::ImagePull),
                waits_until: None,
            }),
            ..Health::default()
        }
    }

    fn says(row: &WorkerRecord, health: &Health) -> Option<(String, String, Value)> {
        let said = last_failure(row, health)?;
        let text = |name: &str| said[name].as_str().unwrap().to_owned();
        Some((text("reason"), text("cause"), said["at"].clone()))
    }

    fn is(reason: &str, cause: &str, at: impl Into<Value>) -> Option<(String, String, Value)> {
        Some((reason.into(), cause.into(), at.into()))
    }

    /// The row's cause is that of the attempt that failed last; what is known of a later one, or of
    /// the pod of that one, goes before it.
    #[test]
    fn a_failure_of_the_attempt_under_way_is_the_last_one() {
        let killed = is("out_of_memory", "ran out of memory", 9);
        let broke_off = is("could_not_start", "the clone broke off", "unknown");
        let second = starts(1, Some(WorkerCause::CloneBrokenOff));
        assert_eq!(says(&second, &Health::default()), broke_off);
        let of = |attempt| says(&second, &failed(EvidenceKind::OutOfMemory, attempt));
        assert_eq!(of(1), killed, "of the attempt under way");
        assert_eq!(of(0), killed, "why the clone broke off");
        let third = starts(2, Some(WorkerCause::CloneBrokenOff));
        let older = failed(EvidenceKind::OutOfMemory, 0);
        assert_eq!(says(&third, &older), broke_off);
        let between = WorkerRecord {
            step: None,
            ..third
        };
        assert_eq!(says(&between, &older), broke_off);
        assert_eq!(says(&starts(0, None), &Health::default()), None);
    }

    /// What kept a pod off is over once its clone is what failed.
    #[test]
    fn a_clone_fails_after_its_pod_came_up() {
        let timeout = is("could_not_start", "the clone took too long", "unknown");
        let row = starts(1, Some(WorkerCause::CloneTimeout));
        for kind in [EvidenceKind::NoRoom, EvidenceKind::CouldNotStart] {
            assert_eq!(says(&row, &failed(kind, 0)), timeout, "{kind:?}");
        }
        let image = "could not start: its image could not be pulled";
        let row = starts(1, Some(WorkerCause::Image));
        let known = failed(EvidenceKind::CouldNotStart, 0);
        assert_eq!(says(&row, &known), is("could_not_start", image, 9));
    }

    /// The cause of a wait is that of the attempt under way.
    #[test]
    fn a_start_that_waits_names_what_it_waits_for() {
        let no_node = "no node of the cluster has room for its pod";
        let row = starts(1, Some(WorkerCause::NoNode));
        let older = failed(EvidenceKind::OutOfMemory, 0);
        assert_eq!(says(&row, &older), is("no_room", no_node, "unknown"));
        let known = failed(EvidenceKind::NoRoom, 1);
        assert_eq!(
            says(&row, &known),
            is("no_room", "finds no room in the cluster", 9)
        );
    }

    /// A start that ended without a worker keeps its cause until its pod is released.
    #[test]
    fn a_start_that_failed_for_good_says_why() {
        let over = |attempts, cause, running_since| WorkerRecord {
            state: WorkerState::Releasing,
            step: None,
            running_since,
            ..starts(attempts, cause)
        };
        let older = failed(EvidenceKind::OutOfMemory, 0);
        let refused = over(1, Some(WorkerCause::CloneRefused), None);
        let cause = "the repository refused the clone";
        assert_eq!(
            says(&refused, &older),
            is("could_not_start", cause, "unknown")
        );
        let late = over(3, Some(WorkerCause::NotOnline), None);
        let cause = "its pod was not ready in time";
        assert_eq!(says(&late, &older), is("could_not_start", cause, "unknown"));
        // One that ran had its start.
        let ran = over(1, Some(WorkerCause::Lost), Some(5));
        assert_eq!(
            says(&ran, &older),
            is("out_of_memory", "ran out of memory", 9)
        );
        let cancelled = WorkerRecord {
            over: Some(Over::Closed),
            ..over(0, None, None)
        };
        assert_eq!(says(&cancelled, &Health::default()), None);
    }

    /// Of a pod whose size nobody can read, nothing is taken from what the next one gets.
    #[test]
    fn a_size_that_cannot_be_read_is_unknown() {
        use micold_core::fleet::daemon_instance::{AppliedSettings, Phase};
        let status = DaemonInstanceStatus {
            applied: Some(AppliedSettings {
                settings_hash: "h".into(),
                memory: "much".into(),
                memory_request: None,
                cpu: "2".into(),
                cpu_request: None,
            }),
            ..DaemonInstanceStatus::new(Phase::Ready)
        };
        let of = |row: &WorkerRecord, status| running(Some(row), status, &Health::default());
        let unknown = || Some(UNKNOWN.to_owned());
        let row = WorkerRecord {
            state: WorkerState::Running,
            ..starts(0, None)
        };
        let size = |memory: Option<String>, cpu| Running {
            request: memory.clone(),
            memory,
            cpu,
        };
        assert_eq!(of(&row, Some(&status)), size(unknown(), Some("2".into())));
        assert_eq!(of(&row, None), size(unknown(), unknown()));
        assert_eq!(of(&starts(0, None), None), size(None, None), "no pod yet");
        // Its daemon tells the limit; the request is what the listener said beside that one.
        let mut health = Health::default();
        health.measurements.memory_limit_mib = Some(4096);
        health.measurements.memory_request_mib = Some(2048);
        for (beside, request) in [(4096, "2Gi"), (8192, UNKNOWN)] {
            health.measurements.memory_request_limit_mib = Some(beside);
            let away = running(Some(&row), None, &health);
            assert_eq!(away.memory.as_deref(), Some("4Gi"));
            assert_eq!(away.request.as_deref(), Some(request), "{beside}");
        }
    }
}
