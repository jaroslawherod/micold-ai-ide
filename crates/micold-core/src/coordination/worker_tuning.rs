//! What the runtime learns from its workers about the size they need (#2996, FR-002, FR-005,
//! FR-040): the failures and the high uses of a limit, as evidence that outlives the worker, and
//! which failure its coordinator is told. Pure: [`look`] judges what the listener and the worker's
//! own daemon said, against what was known before.

pub mod proposal;

pub use crate::platform::client_api::worker_tuning::EvidenceKind;

use serde::{Deserialize, Serialize};

use super::worker_pod::{WorkerRecord, WorkerState};
use super::worker_resize::Resize;
use crate::fleet::daemon_instance::spec::parse_cpu_milli;
use crate::fleet::daemon_instance::{
    AppliedSettings, DaemonInstanceStatus, EndReason, Phase, Reason,
};
use crate::fleet::facts::DaemonFacts;
use crate::fleet::kube_settings::Quantity;
use crate::fleet::worker_report::{ScriptResult, WorkerReport};
use crate::platform::memory::{is_high, Measured};

/// How long a record is kept after its last time (FR-040).
pub const KEPT_SECS: i64 = 30 * 24 * 60 * 60;
/// How long the processor has to be at its limit without a break to be evidence (FR-040).
pub const CPU_HIGH_SECS: i64 = 60;
/// How old the stored measured values of a worker that is there may be: what a worker that is gone
/// had is known to this.
pub const MEASURED_SECS: i64 = 30;
/// How long the new pod of a worker that ran may find no node or no image before that is a failure:
/// a pull that is tried again and a node that is being made are none.
pub const STUCK_SECS: i64 = 30;
/// How long the end of a container that cut off a turn is left to the message of that turn, which goes
/// 30 seconds after the session is back (#2995): short enough for the minute of FR-005.
pub const CUT_OFF_SECS: i64 = 50;

/// The request of a worker of which nobody could tell it: it is no request in force.
pub const REQUEST_UNKNOWN: &str = "unknown";

/// What the source of the end of a container begins with.
const ENDED: &str = "end:";

/// One thing that was seen of a worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sighting {
    /// What it is.
    pub kind: EvidenceKind,
    /// What was measured.
    pub measured: String,
    /// The limit that the worker had, a quantity as [`memory_value`] and [`cpu_value`] write it;
    /// empty when nobody said.
    pub value_in_force: String,
    /// The memory request that it had, of a kind that names memory: `None` when it was the limit,
    /// [`REQUEST_UNKNOWN`] when nobody could tell (#3110).
    pub request_in_force: Option<String>,
    /// The exit code, when there is one.
    pub exit_code: Option<i32>,
    /// When, in Unix seconds.
    pub at: i64,
    /// What it was read from: the same event has the same source.
    pub source: String,
}

/// A row of `worker_evidence`: one for all repeats of a kind on one worker under one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceRecord {
    /// Its id.
    pub id: String,
    /// The project's id.
    pub project: String,
    /// The coordinator that started the worker.
    pub coordinator: String,
    /// The worker's unit.
    pub unit: String,
    /// The queue task, when there was one.
    pub task: Option<String>,
    /// How often it was seen.
    pub count: u32,
    /// When it was seen first.
    pub first_at: i64,
    /// What was seen last.
    pub last: Sighting,
}

impl EvidenceRecord {
    /// The record of `row`'s worker for its first `sighting`.
    #[must_use]
    pub fn first(id: String, row: &WorkerRecord, sighting: Sighting) -> Self {
        Self {
            id,
            project: row.project.clone(),
            coordinator: row.coordinator.clone(),
            unit: row.unit.clone(),
            task: row.task.clone(),
            count: 1,
            first_at: sighting.at,
            last: sighting,
        }
    }

    /// The record once `sighting` was seen too; `None` when it says nothing new.
    #[must_use]
    pub fn repeated(&self, sighting: &Sighting) -> Option<Self> {
        let same = self.last.source == sighting.source;
        if same && sighting.at <= self.last.at {
            return None;
        }
        Some(Self {
            count: self.count.saturating_add(u32::from(!same)),
            last: Sighting {
                at: self.last.at.max(sighting.at),
                ..sighting.clone()
            },
            ..self.clone()
        })
    }

    /// Whether it is no longer kept at `now`.
    #[must_use]
    pub fn is_over(&self, now: i64) -> bool {
        now.saturating_sub(self.last.at) >= KEPT_SECS
    }
}

/// The last failure of a worker, as its row keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerFailure {
    /// What it was.
    pub kind: EvidenceKind,
    /// When, in Unix seconds.
    pub at: i64,
    /// The limit that it was under: a quantity of memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<String>,
    /// The exit code, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// What it was read from.
    pub source: String,
    /// The failed attempts of the worker's start before it.
    pub attempt: u32,
    /// Whether its coordinator was told, or another message tells it.
    pub told: bool,
    /// What kept its pod off, for one that did not start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Reason>,
    /// Until when, in Unix seconds, the message of the turn that it cut off may tell it (#2995);
    /// `None` for one that has its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_until: Option<i64>,
}

impl WorkerFailure {
    /// It in plain words, after "it" or "its workspace".
    #[must_use]
    pub fn words(&self) -> String {
        let kind = self.kind.words();
        match (self.kind, &self.limit, self.exit_code) {
            (EvidenceKind::OutOfMemory, Some(limit), _) => format!("{kind} (its limit is {limit})"),
            (EvidenceKind::Error, _, Some(code)) => format!("{kind} (exit code {code})"),
            _ => kind.to_owned(),
        }
    }

    /// [`Self::words`] with what kept its pod off.
    #[must_use]
    pub fn detail(&self) -> String {
        match self.why {
            Some(why) => format!("{}: {}", self.words(), kept_off_words(why)),
            None => self.words(),
        }
    }
}

/// What kept a pod off, in plain words without a name.
fn kept_off_words(why: Reason) -> &'static str {
    match why {
        Reason::TemplateMissing => "the template of the workers is missing",
        Reason::TemplateInvalid => "the template of the workers is not valid",
        Reason::TemplateFull => "every place of the template is taken",
        Reason::Unschedulable => "no node has room for its size",
        Reason::QuotaExceeded => "the quota of the namespace is used up",
        Reason::ImagePull => "its image could not be pulled",
        Reason::StorageFailed | Reason::StorageDrift => "its pod got no volume",
        Reason::CrashLoop => "it ends again and again",
        Reason::Unsupported
        | Reason::EnrollmentTokenUnavailable
        | Reason::NameClash
        | Reason::Internal
        | Reason::RolloutPending
        | Reason::IdentityMissing => "its pod could not be made",
    }
}

/// The last measured values of a worker, and what of it is counted already.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Measurements {
    /// When they were received, in Unix seconds; `None` before the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    /// The memory in use without the page cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_mib: Option<u64>,
    /// The memory limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_limit_mib: Option<u64>,
    /// The memory request that the listener named last (#3110).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_request_mib: Option<u64>,
    /// The memory limit of that pod: its daemon tells the limit alone, so the request is that of
    /// another pod when this is not the limit it reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_request_limit_mib: Option<u64>,
    /// The other values.
    #[serde(flatten)]
    pub measured: Measured,
    /// The run of the start-up script that was looked at last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_script: Option<String>,
    /// The newest end of its container that was looked at, in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_end: Option<i64>,
    /// Why its pod does not start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stuck: Option<Stuck>,
    /// The failures that are not told yet: of the start that goes on the last one of each kind over all
    /// its attempts, which are told once the worker runs, and those with a time in
    /// [`WorkerFailure::waits_until`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untold: Vec<WorkerFailure>,
}

/// What keeps the pod of a worker from starting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stuck {
    /// What the listener names.
    pub reason: Reason,
    /// Since when, in Unix seconds.
    pub since: i64,
    /// The attempt of the start whose pod it is.
    pub attempt: u32,
    /// Whether it is counted.
    pub seen: bool,
}

/// What the row of a worker keeps of its size and failures, beside [`WorkerRecord`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Health {
    /// Its last failure.
    pub failure: Option<WorkerFailure>,
    /// The highest memory in use over all its pods, in MiB.
    pub memory_peak_mib: Option<u64>,
    /// When that was.
    pub memory_peak_at: Option<i64>,
    /// The last measured values.
    pub measurements: Measurements,
    /// What its daemon said last of the settings of its project, masked.
    pub report: WorkerReport,
}

impl Health {
    /// The last failure that waits for the message of the turn it cut off.
    #[must_use]
    pub fn of_cut_off(&self) -> Option<&WorkerFailure> {
        let mut waits = self.measurements.untold.iter().rev();
        waits.find(|failure| failure.waits_until.is_some())
    }

    /// It with the measured values that the worker's daemon reports, received at `at`, when they are
    /// newer: for a reader between two looks, which store them only now and then. What it says of the
    /// settings is not in it: a look stores that at once, and masks it.
    #[must_use]
    pub fn with_report(mut self, facts: &DaemonFacts, at: i64) -> Self {
        if self.measurements.at.is_none_or(|known| at >= known) {
            self.peaks(facts);
            self.measurements.take(facts, at);
        }
        self
    }

    fn peaks(&mut self, facts: &DaemonFacts) {
        let new = &facts.measured;
        if let (Some(peak), Some(at)) = (new.memory_peak_mib, new.memory_peak_at) {
            if self.memory_peak_mib.is_none_or(|known| peak > known) {
                self.memory_peak_mib = Some(peak);
                self.memory_peak_at = Some(secs(at));
            }
        }
    }
}

impl Measurements {
    fn take(&mut self, facts: &DaemonFacts, at: i64) {
        self.at = Some(at);
        let memory = facts.memory;
        self.memory_mib = memory.map(|m| m.limit_mib.saturating_sub(m.available_mib));
        self.memory_limit_mib = memory.map(|m| m.limit_mib);
        self.measured = facts.measured;
    }

    /// Keep the memory that the listener wrote of the pod: its request is known by nobody else.
    fn take_applied(&mut self, applied: &AppliedSettings) {
        let request = applied.memory_request.as_ref().unwrap_or(&applied.memory);
        let (limit, request) = (memory_mib_of(&applied.memory), memory_mib_of(request));
        if let (Some(_), Some(_)) = (limit, request) {
            self.memory_request_limit_mib = limit;
            self.memory_request_mib = request;
        }
    }

    /// The memory request of the pod whose daemon reads the limit `limit_mib`; `None` while the
    /// listener told none of a pod with this limit.
    #[must_use]
    pub fn request_beside(&self, limit_mib: Option<u64>) -> Option<u64> {
        let known = limit_mib.is_some() && self.memory_request_limit_mib == limit_mib;
        self.memory_request_mib.filter(|_| known)
    }
}

/// A memory request as evidence keeps it beside the memory limit: `None` when it is that one.
fn beside_limit(limit: Option<u64>, request: Option<u64>) -> Option<String> {
    match (limit, request) {
        (Some(_), Some(_)) if limit == request => None,
        (_, Some(request)) => Some(memory_value(request)),
        (_, None) => Some(REQUEST_UNKNOWN.to_owned()),
    }
}

/// What is there to look at.
#[derive(Debug, Clone, Copy)]
pub struct Sources<'a> {
    /// The worker.
    pub row: &'a WorkerRecord,
    /// What its daemon reported last, and when that was received.
    pub facts: Option<(&'a DaemonFacts, i64)>,
    /// What the listener says of its pod, when it was read.
    pub status: Option<&'a DaemonInstanceStatus>,
    /// `status.lastTermination.finishedAt` in Unix seconds.
    pub ended_at: Option<i64>,
    /// Unix seconds now.
    pub now: i64,
    /// Whether its daemon is linked: whatever its pod's status names then does not keep it off.
    pub linked: bool,
    /// Since when a failure belongs to the absence that `worker_unreachable` tells in this look;
    /// `None` when it tells none.
    pub told_away: Option<i64>,
    /// Whether the worker was in a turn when last heard of, or its cut-off turn is still to be told.
    pub in_turn: bool,
}

impl Sources<'_> {
    /// Until when `failure` waits for the message of the turn that it cut off: only the end of the whole
    /// container cuts one off, and a worker that gets another pod first is not back in time.
    fn waits(&self, failure: &WorkerFailure) -> Option<i64> {
        let ended = failure.source.starts_with(ENDED);
        let cut_off = self.in_turn && self.row.state == WorkerState::Running && ended;
        cut_off.then(|| failure.at.min(self.now) + CUT_OFF_SECS)
    }
}

/// What one look came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What the row keeps from now on.
    pub health: Health,
    /// The evidence, oldest first.
    pub sightings: Vec<Sighting>,
    /// The failures that `worker_failed` tells, as far as no message of the kind is unread.
    pub tell: Vec<WorkerFailure>,
}

/// A size of memory as evidence names it: in whole MiB, which is all that a daemon can tell of its
/// limit, so that a limit is the same value whoever read it.
#[must_use]
pub fn memory_value(mib: u64) -> String {
    Quantity(mib.saturating_mul(1 << 20)).to_k8s()
}

/// A processor size as evidence names it.
#[must_use]
pub fn cpu_value(milli: u64) -> String {
    if milli.is_multiple_of(1000) {
        (milli / 1000).to_string()
    } else {
        format!("{milli}m")
    }
}

/// `quantity` of a processor, as the cluster writes it, as [`cpu_value`] does.
#[must_use]
pub fn cpu_of(quantity: &str) -> Option<String> {
    parse_cpu_milli(quantity.trim()).map(|milli| cpu_value(milli.into()))
}

/// The memory of a quantity of the cluster in whole MiB, as [`memory_value`] takes it.
#[must_use]
pub fn memory_mib_of(quantity: &str) -> Option<u64> {
    Some(Quantity::parse_k8s(quantity.trim())?.0 >> 20)
}

/// `quantity` of memory, as the cluster writes it, as [`memory_value`] does.
#[must_use]
pub fn memory_of(quantity: &str) -> Option<String> {
    Quantity::parse_k8s(quantity.trim()).map(|q| memory_value(q.0 >> 20))
}

/// What the `sources` say that `known` does not have; `None` for nothing. A unit that is over is
/// left alone: its pod is on its way out.
#[must_use]
pub fn look(known: &Health, sources: &Sources<'_>) -> Option<Found> {
    let Sources { row, .. } = *sources;
    if row.over.is_some() || row.state == WorkerState::Releasing {
        return None;
    }
    let mut health = known.clone();
    let mut sightings = Vec::new();
    if let Some(applied) = sources.status.and_then(|status| status.applied.as_ref()) {
        health.measurements.take_applied(applied);
    }
    if let Some((facts, at)) = sources.facts {
        sightings.extend(measured(&mut health, facts, at));
        sightings.extend(script(&mut health, facts, at));
    }
    if let Some(status) = sources.status {
        sightings.extend(ended(&mut health, status, sources));
        sightings.extend(stuck(&mut health, status, sources));
    }
    sightings.sort_by_key(|seen| seen.at);

    // A script that failed keeps nobody from working: it has a message of its own, and hides no
    // failure of the pod.
    let of_pod =
        |seen: &&Sighting| seen.kind.is_failure() && seen.kind != EvidenceKind::ScriptFailed;
    let failures = sightings.iter().filter(of_pod);
    let failures: Vec<WorkerFailure> = failures
        .map(|seen| failure(seen, row, health.measurements.stuck))
        .collect();
    if let Some(last) = failures.last() {
        health.failure = Some(last.clone());
    }
    // What happened while it started comes first.
    let mut untold = std::mem::take(&mut health.measurements.untold);
    let mut tell = Vec::new();
    if row.state == WorkerState::Starting {
        for failure in failures {
            untold.retain(|known| known.kind != failure.kind);
            untold.push(failure);
        }
        // A pod that did not come up is the matter of its own attempt; any other failure is told
        // whichever attempt it ended.
        untold.retain(|f| f.kind != EvidenceKind::CouldNotStart || f.attempt == row.attempts);
        health.measurements.untold = untold;
    } else {
        // A start that waited for its pod and got it has nothing to say.
        untold.retain(|f| f.kind != EvidenceKind::CouldNotStart);
        untold.extend(failures.into_iter().map(|failure| WorkerFailure {
            waits_until: sources.waits(&failure),
            ..failure
        }));
        // No room is the matter of `worker_unreachable`, which names the last failure, too.
        untold.retain(|failure| failure.kind != EvidenceKind::NoRoom);
        for failure in untold {
            let of_absence = sources.told_away.is_some_and(|since| failure.at >= since);
            let waits = failure.waits_until.is_some_and(|until| sources.now < until);
            if waits && row.resize == Resize::None && !of_absence {
                health.measurements.untold.push(failure);
                continue;
            }
            let last = health.failure.as_ref();
            if !(of_absence && last.is_some_and(|last| last.source == failure.source)) {
                tell.push(WorkerFailure {
                    told: true,
                    waits_until: None,
                    ..failure
                });
            }
        }
        if let Some(failure) = &mut health.failure {
            failure.told = true;
        }
    }
    let found = health != *known || !sightings.is_empty() || !tell.is_empty();
    found.then_some(Found {
        health,
        sightings,
        tell,
    })
}

/// The attempt whose pod `row` has: between two attempts still that of the one that is over.
fn attempt_of(row: &WorkerRecord) -> u32 {
    let over = row.state == WorkerState::Starting && row.step.is_none();
    row.attempts.saturating_sub(u32::from(over))
}

fn failure(seen: &Sighting, row: &WorkerRecord, stuck: Option<Stuck>) -> WorkerFailure {
    let kept_off = matches!(
        seen.kind,
        EvidenceKind::NoRoom | EvidenceKind::CouldNotStart
    );
    WorkerFailure {
        kind: seen.kind,
        at: seen.at,
        limit: Some(seen.value_in_force.clone()).filter(|value| !value.is_empty()),
        exit_code: seen.exit_code,
        source: seen.source.clone(),
        attempt: attempt_of(row),
        told: false,
        why: stuck.filter(|_| kept_off).map(|stuck| stuck.reason),
        waits_until: None,
    }
}

fn secs(at: u64) -> i64 {
    i64::try_from(at).unwrap_or(i64::MAX)
}

/// Whether the processor was at its limit for long enough at `at`.
fn is_long(measured: &Measured, at: i64) -> bool {
    let since = measured.cpu_high_since;
    since.is_some_and(|since| at - secs(since) >= CPU_HIGH_SECS)
}

/// What the report `facts`, received at `at`, says.
fn measured(health: &mut Health, facts: &DaemonFacts, at: i64) -> Vec<Sighting> {
    let (new, had) = (&facts.measured, health.measurements.measured);
    let of_process = format!("{}", new.process_started_at.unwrap_or(0));
    let same = new.process_started_at == had.process_started_at;
    let limit = facts.memory.map(|memory| memory.limit_mib);
    let value = limit.map(memory_value).unwrap_or_default();
    let request = beside_limit(limit, health.measurements.request_beside(limit));
    let mut seen = Vec::new();
    let mut see = |kind, measured, value_in_force, at, source| {
        seen.push(Sighting {
            kind,
            measured,
            value_in_force,
            request_in_force: request.clone().filter(|_| kind.names_request()),
            exit_code: None,
            at,
            source,
        });
    };
    health.peaks(facts);
    let kills = new.oom_kills.unwrap_or(0);
    let counted = had.oom_kills.filter(|_| same).unwrap_or(0);
    if kills > counted {
        let source = format!("kills:{of_process}:{kills}");
        let text = format!("{} killed", kills - counted);
        see(EvidenceKind::OutOfMemory, text, value.clone(), at, source);
    }
    if let (Some(peak), Some(peak_at)) = (new.memory_peak_mib, new.memory_peak_at) {
        let other = !same || had.memory_peak_at != new.memory_peak_at;
        if other && limit.is_some_and(|limit| is_high(peak, limit)) {
            let source = format!("peak:{of_process}");
            see(
                EvidenceKind::MemoryUse,
                memory_value(peak),
                value,
                secs(peak_at),
                source,
            );
        }
    }
    let last = health.measurements.at;
    let late = last.is_none_or(|last| at - last >= MEASURED_SECS);
    let long = is_long(new, at);
    let began = long && !last.is_some_and(|last| same && is_long(&had, last));
    if let (true, Some(used), Some(limit)) = (
        long && (late || began),
        new.cpu_use_milli,
        new.cpu_limit_milli,
    ) {
        let source = format!("cpu:{of_process}:{}", new.cpu_high_since.unwrap_or(0));
        see(
            EvidenceKind::CpuUse,
            cpu_value(used),
            cpu_value(limit),
            at,
            source,
        );
    }
    if late || !seen.is_empty() {
        health.measurements.take(facts, at);
    }
    seen
}

/// Take what its daemon says of the settings, and how the start-up script failed, when that is news.
fn script(health: &mut Health, facts: &DaemonFacts, at: i64) -> Option<Sighting> {
    // A daemon that says nothing of the values it has says nothing at all.
    facts.worker.settings_source.as_ref()?;
    health.report.clone_from(&facts.worker);
    let report = facts.worker.script.as_ref()?;
    let of_process = facts.measured.process_started_at.unwrap_or(0);
    let source = format!("script:{of_process}:{}", report.hash);
    let last = &mut health.measurements.last_script;
    if last.as_ref() == Some(&source) {
        return None;
    }
    *last = Some(source.clone());
    (report.result != ScriptResult::Ok).then(|| Sighting {
        kind: EvidenceKind::ScriptFailed,
        measured: report.words(),
        value_in_force: format!("script {}", report.hash.get(..12).unwrap_or(&report.hash)),
        request_in_force: None,
        exit_code: report.exit_code,
        at,
        source,
    })
}

/// How its container ended, when that is news.
fn ended(
    health: &mut Health,
    status: &DaemonInstanceStatus,
    sources: &Sources<'_>,
) -> Option<Sighting> {
    let (end, at) = (status.last_termination.as_ref()?, sources.ended_at?);
    let seen = health.measurements.last_end.is_some_and(|last| at <= last);
    if seen || at < sources.row.created_at || sources.now - at >= KEPT_SECS {
        return None;
    }
    health.measurements.last_end = Some(at);
    let (kind, measured) = match (end.reason, end.exit_code) {
        (EndReason::OutOfMemory, _) => (EvidenceKind::OutOfMemory, "all of it killed".to_owned()),
        (EndReason::Error, Some(code)) => (EvidenceKind::Error, format!("exit code {code}")),
        (EndReason::Error, None) => (EvidenceKind::Error, "an error".to_owned()),
        (EndReason::Evicted, _) if end.for_memory => {
            let measured = "evicted for want of memory".to_owned();
            (EvidenceKind::EvictedForMemory, measured)
        }
        (EndReason::Evicted, _) => (EvidenceKind::Evicted, "evicted".to_owned()),
        (EndReason::Other, _) => return None,
    };
    let request = end.memory_request.as_ref().unwrap_or(&end.memory_limit);
    let request = beside_limit(memory_mib_of(&end.memory_limit), memory_mib_of(request));
    Some(Sighting {
        kind,
        measured,
        value_in_force: memory_of(&end.memory_limit).unwrap_or_default(),
        request_in_force: request.filter(|_| kind.names_request()),
        exit_code: end.exit_code,
        at,
        source: format!("{ENDED}{at}"),
    })
}

/// What evidence it is that `status` names a reason; `None` for one that keeps no pod off.
fn keeps_off(status: &DaemonInstanceStatus) -> Option<(Reason, EvidenceKind)> {
    let reason = status.reason?;
    let kind = match reason {
        Reason::TemplateFull | Reason::Unschedulable | Reason::QuotaExceeded => {
            EvidenceKind::NoRoom
        }
        Reason::RolloutPending | Reason::StorageDrift => return None,
        Reason::CrashLoop => {
            // A failure of the daemon's container in this pod is told by its end. One that ended
            // well again and again has none, and neither has a container before it.
            let end = status.last_termination.as_ref();
            if end.is_some_and(|end| {
                status.pod_name.as_ref() == Some(&end.pod_name) && end.reason != EndReason::Other
            }) {
                return None;
            }
            EvidenceKind::CouldNotStart
        }
        Reason::TemplateMissing
        | Reason::TemplateInvalid
        | Reason::Unsupported
        | Reason::ImagePull
        | Reason::StorageFailed
        | Reason::EnrollmentTokenUnavailable
        | Reason::NameClash
        | Reason::Internal
        | Reason::IdentityMissing => EvidenceKind::CouldNotStart,
    };
    Some((reason, kind))
}

/// Why its pod does not come up, when it lasts: at once while the worker starts, where the start
/// itself waits.
fn stuck(
    health: &mut Health,
    status: &DaemonInstanceStatus,
    sources: &Sources<'_>,
) -> Option<Sighting> {
    let known = &mut health.measurements.stuck;
    let Some((reason, kind)) = keeps_off(status).filter(|_| !sources.linked) else {
        // Between two crashes the container runs, and nothing is named.
        let between = !sources.linked && status.reason.is_none() && status.phase != Phase::Ready;
        if !(between && known.is_some_and(|k| k.reason == Reason::CrashLoop)) {
            *known = None;
        }
        return None;
    };
    let bound = match sources.row.state {
        WorkerState::Starting => 0,
        _ => STUCK_SECS,
    };
    let attempt = attempt_of(sources.row);
    let same = known.filter(|k| k.attempt == attempt && k.reason.is_room() == reason.is_room());
    let (since, seen) = same.map_or((sources.now, false), |k| (k.since, k.seen));
    let lasts = sources.now - since >= bound;
    *known = Some(Stuck {
        reason,
        since,
        attempt,
        seen: seen || lasts,
    });
    if seen || !lasts {
        return None;
    }
    let size = status.wanted.as_ref().or(status.applied.as_ref());
    Some(Sighting {
        kind,
        // Not the cluster's own words, which name the pod.
        measured: status.reason.map(|r| format!("{r:?}")).unwrap_or_default(),
        value_in_force: size
            .and_then(|size| memory_of(&size.memory))
            .unwrap_or_default(),
        request_in_force: None,
        exit_code: None,
        at: sources.now,
        source: format!("stuck:{since}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::worker_pod::{Accepted, Over, StartStep};
    use crate::fleet::daemon_instance::{AppliedSettings, Termination};
    use crate::sessions::start_gate::MemoryFigures;

    const NOW: i64 = 1_000_000;

    fn row() -> WorkerRecord {
        let start = Accepted {
            unit: "u1".into(),
            coordinator: "c1".into(),
            project: "p".into(),
            branch: "b".into(),
            worktree: "w".into(),
            task: Some("t1".into()),
            start_id: "s".into(),
            has_prompt: false,
            session: Default::default(),
        };
        WorkerRecord {
            state: WorkerState::Running,
            step: None,
            instance: Some("prov-1".into()),
            ..WorkerRecord::accepted(start, 1)
        }
    }

    fn facts(edit: impl FnOnce(&mut Measured)) -> DaemonFacts {
        let mut measured = Measured {
            memory_peak_mib: Some(2000),
            memory_peak_at: Some(900_000),
            oom_kills: Some(0),
            cpu_use_milli: Some(100),
            cpu_limit_milli: Some(2000),
            process_started_at: Some(800_000),
            ..Measured::default()
        };
        edit(&mut measured);
        DaemonFacts {
            memory: Some(MemoryFigures {
                limit_mib: 4096,
                available_mib: 3000,
            }),
            live_workers: 1,
            live_coordinators: 0,
            worker_cap: None,
            memory_floor_mib: None,
            load_limit: 1.0,
            load1: None,
            cores: 1,
            git_author: false,
            measured,
            worker: Default::default(),
        }
    }

    /// One worker, looked at again and again.
    struct Watched {
        row: WorkerRecord,
        health: Health,
        now: i64,
        linked: bool,
        told_away: Option<i64>,
        in_turn: bool,
    }

    impl Watched {
        fn new() -> Self {
            Self {
                row: row(),
                health: Health::default(),
                now: NOW,
                linked: false,
                told_away: None,
                in_turn: false,
            }
        }

        fn look(
            &mut self,
            facts: Option<&DaemonFacts>,
            status: Option<&DaemonInstanceStatus>,
            ended_at: Option<i64>,
        ) -> (Vec<EvidenceKind>, Vec<EvidenceKind>) {
            let found = look(
                &self.health,
                &Sources {
                    row: &self.row,
                    facts: facts.map(|facts| (facts, self.now)),
                    status,
                    ended_at,
                    now: self.now,
                    linked: self.linked,
                    told_away: self.told_away,
                    in_turn: self.in_turn,
                },
            );
            let Some(found) = found else {
                return Default::default();
            };
            self.health = found.health;
            (
                found.sightings.iter().map(|s| s.kind).collect(),
                found.tell.iter().map(|f| f.kind).collect(),
            )
        }

        fn measure(&mut self, facts: &DaemonFacts) -> (Vec<EvidenceKind>, Vec<EvidenceKind>) {
            self.look(Some(facts), None, None)
        }
    }

    fn end_of(reason: EndReason, exit_code: i32) -> DaemonInstanceStatus {
        DaemonInstanceStatus {
            last_termination: Some(Termination {
                reason,
                exit_code: Some(exit_code),
                finished_at: "x".into(),
                memory_limit: "4294967296".into(),
                memory_request: None,
                for_memory: false,
                pod_name: "micold-prov-1-a".into(),
                restart_count: 1,
            }),
            ..DaemonInstanceStatus::new(Phase::Ready)
        }
    }

    use EvidenceKind::{CouldNotStart, CpuUse, Error, Evicted, MemoryUse, NoRoom, OutOfMemory};
    const NOTHING: (Vec<EvidenceKind>, Vec<EvidenceKind>) = (vec![], vec![]);

    #[test]
    fn a_kind_is_stored_as_its_word() {
        for kind in [
            OutOfMemory,
            Error,
            Evicted,
            EvidenceKind::EvictedForMemory,
            NoRoom,
            EvidenceKind::ScriptFailed,
            CouldNotStart,
            EvidenceKind::Unknown,
            MemoryUse,
            CpuUse,
        ] {
            assert_eq!(EvidenceKind::parse(kind.as_str()), Some(kind));
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.as_str());
            assert_eq!(kind.is_failure(), !matches!(kind, MemoryUse | CpuUse));
        }
        assert_eq!(EvidenceKind::parse("odd"), None);
    }

    #[test]
    fn a_limit_is_the_same_value_whoever_read_it() {
        assert_eq!(memory_value(4096), "4Gi");
        assert_eq!(memory_value(4608), "4608Mi");
        assert_eq!(memory_of("4294967296").as_deref(), Some("4Gi"));
        assert_eq!(memory_of("4Gi").as_deref(), Some("4Gi"));
        // A daemon reads this limit as 3814 MiB.
        assert_eq!(memory_of("4G").as_deref(), Some("3814Mi"));
        assert_eq!(memory_of("odd"), None);
        assert_eq!(
            (cpu_value(2000), cpu_value(2500)),
            ("2".into(), "2500m".into())
        );
    }

    /// FR-021: each run of a script that fails is evidence once, is no failure of the pod, and what
    /// the daemon says is kept; one that ends well is no evidence.
    #[test]
    fn a_script_that_failed_is_counted_once_a_run_and_is_no_failure_of_the_pod() {
        let ran = |process: u64, result: &str| {
            let mut said = facts(|m| m.process_started_at = Some(process));
            said.worker = serde_json::from_value(serde_json::json!({
                "settings_source": "s",
                "script": {"hash": "0123456789abcdef", "result": result, "exit_code": 3,
                    "duration_ms": 1, "tail": "t"}
            }))
            .unwrap();
            said
        };
        let mut watched = Watched::new();
        let failed = ran(1, "failed");
        let seen = (vec![EvidenceKind::ScriptFailed], vec![]);
        assert_eq!(watched.measure(&failed), seen);
        assert_eq!(watched.health.report, failed.worker);
        assert_eq!(watched.health.failure, None);
        assert_eq!(watched.measure(&failed), NOTHING);
        assert_eq!(watched.measure(&ran(2, "timed_out")), seen, "another start");
        assert_eq!(watched.measure(&ran(3, "ok")), NOTHING);
        assert_eq!(watched.health.report, ran(3, "ok").worker);
        // A daemon that is asked too early says nothing of it.
        watched.measure(&facts(|_| {}));
        assert_eq!(watched.health.report, ran(3, "ok").worker);
    }

    fn killed(at: i64, source: &str) -> Sighting {
        Sighting {
            kind: OutOfMemory,
            measured: "1".into(),
            value_in_force: "4Gi".into(),
            request_in_force: None,
            exit_code: Some(137),
            at,
            source: source.into(),
        }
    }

    /// FR-040: one record with a count and the last time; the same event counts once.
    #[test]
    fn a_repeat_raises_the_count_and_the_same_source_does_not() {
        let first = EvidenceRecord::first("e".into(), &row(), killed(100, "a"));
        assert_eq!((first.count, first.first_at, first.last.at), (1, 100, 100));
        assert_eq!(
            (first.unit.as_str(), first.task.as_deref()),
            ("u1", Some("t1"))
        );
        assert_eq!(first.repeated(&killed(100, "a")), None);
        let twice = first.repeated(&killed(160, "b")).unwrap();
        assert_eq!((twice.count, twice.first_at, twice.last.at), (2, 100, 160));
        // A use that goes on is the same one, and lasts longer.
        let on = twice.repeated(&killed(190, "b")).unwrap();
        assert_eq!((on.count, on.last.at), (2, 190));
        assert_eq!(on.repeated(&killed(180, "b")), None);
    }

    #[test]
    fn a_record_is_kept_for_thirty_days_after_its_last_time() {
        let record = EvidenceRecord::first("e".into(), &row(), killed(100, "a"));
        let last = record.repeated(&killed(500, "b")).unwrap();
        let days = 30 * 86_400;
        assert!(!last.is_over(500 + days - 1));
        assert!(last.is_over(500 + days));
    }

    /// US1.1: the counter of killed processes.
    #[test]
    fn each_kill_that_the_daemon_counts_is_one_failure() {
        let mut w = Watched::new();
        assert_eq!(w.measure(&facts(|_| {})), NOTHING);
        w.now += 10;
        let one = facts(|m| m.oom_kills = Some(1));
        assert_eq!(w.measure(&one), (vec![OutOfMemory], vec![OutOfMemory]));
        let failure = w.health.failure.clone().unwrap();
        assert_eq!(
            (failure.kind, failure.at, failure.told),
            (OutOfMemory, NOW + 10, true)
        );
        assert_eq!(failure.limit.as_deref(), Some("4Gi"));
        assert!(failure.words().contains("4Gi"), "{}", failure.words());
        for _ in 0..10 {
            w.now += 10;
            assert_eq!(w.measure(&one), NOTHING, "the same kill");
        }
        w.now += 10;
        let more = facts(|m| m.oom_kills = Some(3));
        assert_eq!(w.measure(&more).0, [OutOfMemory]);
        // The container started again: its counter begins at zero, so one is a new one.
        w.now += 10;
        let again = facts(|m| {
            m.oom_kills = Some(1);
            m.process_started_at = Some(NOW as u64);
        });
        assert_eq!(w.measure(&again).0, [OutOfMemory]);
        w.now += 10;
        assert_eq!(w.measure(&again), NOTHING);
    }

    /// The end of the whole container, which only the listener sees.
    #[test]
    fn each_failed_end_of_the_container_is_one_failure_and_a_good_end_is_none() {
        for (reason, code, kind) in [
            (EndReason::OutOfMemory, 137, Some(OutOfMemory)),
            (EndReason::Error, 1, Some(Error)),
            (EndReason::Evicted, 137, Some(Evicted)),
            (EndReason::Other, 0, None),
        ] {
            let mut w = Watched::new();
            let status = end_of(reason, code);
            let seen = w.look(None, Some(&status), Some(NOW - 5));
            let kinds: Vec<_> = kind.into_iter().collect();
            assert_eq!(seen, (kinds.clone(), kinds), "{reason:?}");
            assert_eq!(w.health.failure.is_some(), kind.is_some(), "{reason:?}");
            assert_eq!(w.look(None, Some(&status), Some(NOW - 5)), NOTHING, "seen");
            if let Some(failure) = &w.health.failure {
                assert_eq!((failure.at, failure.exit_code), (NOW - 5, Some(code)));
                assert_eq!(failure.limit.as_deref(), Some("4Gi"));
            }
            w.now += 60;
            let next = w.look(None, Some(&status), Some(NOW + 50));
            assert_eq!(next.0.len(), usize::from(kind.is_some()), "a later one");
        }
    }

    /// FR-005: the end that cut off a turn is left to the message of #2995 for a while, and is told
    /// within the minute whatever comes of that.
    #[test]
    fn an_end_that_cuts_off_a_turn_waits_for_the_message_of_that_turn() {
        let status = end_of(EndReason::OutOfMemory, 137);
        let waiting = || {
            let mut w = Watched::new();
            w.in_turn = true;
            let seen = w.look(None, Some(&status), Some(NOW - 5));
            assert_eq!(seen, (vec![OutOfMemory], vec![]));
            assert_eq!(w.health.of_cut_off(), w.health.measurements.untold.last());
            assert!(w.health.of_cut_off().is_some());
            // The session is back, and idle.
            w.in_turn = false;
            w
        };
        let mut w = waiting();
        w.now = NOW - 5 + CUT_OFF_SECS - 1;
        assert_eq!(w.look(None, Some(&status), Some(NOW - 5)), NOTHING);
        w.now += 1;
        let (_, told) = w.look(None, Some(&status), Some(NOW - 5));
        assert_eq!(told, [OutOfMemory]);
        assert_eq!(w.health.of_cut_off(), None);
        assert_eq!(w.look(None, Some(&status), Some(NOW - 5)), NOTHING);

        let mut w = waiting();
        w.row.resize = Resize::Suspending;
        let (_, told) = w.look(None, Some(&status), Some(NOW - 5));
        assert_eq!(told, [OutOfMemory], "it gets another pod first");

        // A clock of the cluster that is ahead does not put it off.
        let mut w = Watched::new();
        w.in_turn = true;
        w.look(None, Some(&status), Some(NOW + 40));
        w.now = NOW + CUT_OFF_SECS;
        let (_, told) = w.look(None, Some(&status), Some(NOW + 40));
        assert_eq!(told, [OutOfMemory]);

        // A killed process leaves the session its turn.
        let mut w = Watched::new();
        w.in_turn = true;
        let one = facts(|m| m.oom_kills = Some(1));
        assert_eq!(w.measure(&one).1, [OutOfMemory]);
    }

    /// One look finds a kill of a child and the end of its container: two events, each once, and
    /// both looks after it find nothing.
    #[test]
    fn two_sources_do_not_make_each_other_new_again() {
        let mut w = Watched::new();
        let facts = facts(|m| m.oom_kills = Some(1));
        let status = end_of(EndReason::Error, 1);
        let (seen, told) = w.look(Some(&facts), Some(&status), Some(NOW + 1));
        assert_eq!((seen.len(), told.len()), (2, 2));
        assert_eq!(
            w.health.failure.as_ref().unwrap().kind,
            Error,
            "the last one"
        );
        assert_eq!(w.look(Some(&facts), Some(&status), Some(NOW + 1)), NOTHING);
        assert_eq!(w.look(Some(&facts), Some(&status), Some(NOW + 1)), NOTHING);
    }

    /// An end from before the row, or one whose record is over, is not told anew.
    #[test]
    fn an_old_end_is_no_news() {
        let status = end_of(EndReason::OutOfMemory, 137);
        let mut w = Watched::new();
        w.now = NOW + KEPT_SECS;
        assert_eq!(w.look(None, Some(&status), Some(NOW)), NOTHING);
        let mut w = Watched::new();
        w.row.created_at = NOW - 100;
        assert_eq!(w.look(None, Some(&status), Some(NOW - 101)), NOTHING);
    }

    #[test]
    fn a_peak_above_ninety_percent_of_the_limit_is_evidence_and_nobody_is_told() {
        let mut w = Watched::new();
        let peak =
            |mib, at| facts(|m| (m.memory_peak_mib, m.memory_peak_at) = (Some(mib), Some(at)));
        assert_eq!(
            w.measure(&peak(3686, 900_001)),
            NOTHING,
            "90% is not above it"
        );
        w.now += 10;
        assert_eq!(w.measure(&peak(3687, 900_002)), (vec![MemoryUse], vec![]));
        assert_eq!(
            (w.health.memory_peak_mib, w.health.memory_peak_at),
            (Some(3687), Some(900_002))
        );
        w.now += 10;
        assert_eq!(w.measure(&peak(3687, 900_002)), NOTHING);
        w.now += 40;
        assert_eq!(
            w.measure(&peak(3687, 900_002)),
            NOTHING,
            "stored again, no other event"
        );
        assert!(w.health.failure.is_none());
        // A new pod has a peak of its own; the worker's stays.
        w.now += 40;
        let fresh = facts(|m| {
            (m.memory_peak_mib, m.memory_peak_at) = (Some(100), Some(950_000));
            m.process_started_at = Some(940_000);
        });
        assert_eq!(w.measure(&fresh), NOTHING);
        assert_eq!(w.health.memory_peak_mib, Some(3687));
    }

    #[test]
    fn the_processor_at_its_limit_for_a_minute_is_evidence() {
        let mut w = Watched::new();
        let busy = facts(|m| {
            m.cpu_use_milli = Some(1900);
            m.cpu_high_since = Some(NOW as u64);
        });
        w.now = NOW + 59;
        assert_eq!(w.measure(&busy), NOTHING);
        w.now = NOW + 60;
        assert_eq!(w.measure(&busy), (vec![CpuUse], vec![]));
        w.now = NOW + 61;
        assert_eq!(w.measure(&busy), NOTHING);
        w.now = NOW + 60 + MEASURED_SECS;
        assert_eq!(w.measure(&busy), (vec![CpuUse], vec![]), "it goes on");
    }

    /// FR-003: a worker that is gone has values no older than the last ones of that time.
    #[test]
    fn the_measured_values_are_stored_every_thirty_seconds() {
        let mut w = Watched::new();
        let _ = w.measure(&facts(|_| {}));
        let had = w.health.measurements.clone();
        assert_eq!(
            (had.at, had.memory_mib, had.memory_limit_mib),
            (Some(NOW), Some(1096), Some(4096))
        );
        w.now += MEASURED_SECS - 1;
        let next = facts(|m| m.cpu_use_milli = Some(700));
        let _ = w.measure(&next);
        assert_eq!(w.health.measurements, had);
        w.now += 1;
        let _ = w.measure(&next);
        assert_eq!(w.health.measurements.measured.cpu_use_milli, Some(700));
        let had = w.health.clone();
        w.now += 1000;
        assert_eq!(w.look(None, None, None), NOTHING);
        assert_eq!(w.health, had, "kept while it says nothing");
    }

    fn waiting(reason: Reason) -> DaemonInstanceStatus {
        DaemonInstanceStatus {
            wanted: Some(AppliedSettings {
                settings_hash: "h".into(),
                memory: "8Gi".into(),
                memory_request: None,
                cpu: "1".into(),
                cpu_request: None,
            }),
            ..DaemonInstanceStatus::new(Phase::Starting).with_reason(reason)
        }
    }

    /// The pod of a worker that ran is made again and does not come up.
    #[test]
    fn a_new_pod_that_does_not_start_is_a_failure_once_it_lasts() {
        for (reason, kind, told) in [
            (Reason::ImagePull, CouldNotStart, vec![CouldNotStart]),
            (Reason::StorageFailed, CouldNotStart, vec![CouldNotStart]),
            // `worker_unreachable` says it.
            (Reason::Unschedulable, NoRoom, vec![]),
            (Reason::QuotaExceeded, NoRoom, vec![]),
        ] {
            let mut w = Watched::new();
            w.row.unlinked_since = Some(NOW);
            let status = waiting(reason);
            assert_eq!(
                w.look(None, Some(&status), None),
                NOTHING,
                "{reason:?}: at once"
            );
            w.now = NOW + STUCK_SECS;
            assert_eq!(
                w.look(None, Some(&status), None),
                (vec![kind], told),
                "{reason:?}"
            );
            assert_eq!(
                w.health.failure.as_ref().unwrap().limit.as_deref(),
                Some("8Gi")
            );
            w.now += 100;
            assert_eq!(
                w.look(None, Some(&status), None),
                NOTHING,
                "{reason:?}: the same"
            );
            let up = DaemonInstanceStatus::new(Phase::Ready);
            assert_eq!(w.look(None, Some(&up), None), NOTHING);
            assert_eq!(
                w.look(None, Some(&status), None),
                NOTHING,
                "{reason:?}: anew"
            );
            w.now += STUCK_SECS;
            assert_eq!(
                w.look(None, Some(&status), None).0,
                [kind],
                "{reason:?}: again"
            );
        }
        let mut w = Watched::new();
        for _ in 0..3 {
            w.now += 100;
            let slow = waiting(Reason::RolloutPending);
            assert_eq!(w.look(None, Some(&slow), None), NOTHING);
        }
    }

    /// FR-005: whatever keeps the pod from starting is told, and what does not is no failure.
    #[test]
    fn every_reason_that_keeps_a_worker_off_is_a_failure() {
        let last = |w: &mut Watched, status: &DaemonInstanceStatus| {
            let _ = w.look(None, Some(status), None);
            w.now += STUCK_SECS;
            w.look(None, Some(status), None)
        };
        for reason in Reason::ALL {
            let expected = match reason {
                Reason::RolloutPending | Reason::StorageDrift => NOTHING,
                room if room.is_room() => (vec![NoRoom], vec![]),
                _ => (vec![CouldNotStart], vec![CouldNotStart]),
            };
            let status = waiting(reason);
            assert_eq!(last(&mut Watched::new(), &status), expected, "{reason:?}");
            // The pod before a change that could not be written runs on.
            let mut linked = Watched::new();
            linked.linked = true;
            assert_eq!(last(&mut linked, &status), NOTHING, "{reason:?}, linked");
        }
        // How the container itself ended is told by its end.
        let mut own = waiting(Reason::CrashLoop);
        own.pod_name = Some("micold-prov-1-a".into());
        own.last_termination = end_of(EndReason::Error, 1).last_termination;
        assert_eq!(last(&mut Watched::new(), &own), NOTHING);
        own.pod_name = Some("micold-prov-1-b".into());
        assert_eq!(last(&mut Watched::new(), &own).0, [CouldNotStart]);
        // An end without a failure tells nothing, so the loop does.
        own.pod_name = Some("micold-prov-1-a".into());
        own.last_termination = end_of(EndReason::Other, 0).last_termination;
        assert_eq!(last(&mut Watched::new(), &own).1, [CouldNotStart]);
    }

    /// What kept the pod off stays known when it came up, and says no name.
    #[test]
    fn a_pod_that_was_kept_off_says_what_did_it() {
        let mut w = Watched::new();
        w.row.state = WorkerState::Starting;
        w.look(None, Some(&waiting(Reason::ImagePull)), None);
        w.look(None, Some(&DaemonInstanceStatus::new(Phase::Ready)), None);
        let failure = w.health.failure.clone().unwrap();
        assert_eq!(failure.why, Some(Reason::ImagePull));
        let detail = "could not start: its image could not be pulled";
        assert_eq!(failure.detail(), detail);
        w.look(None, Some(&end_of(EndReason::Error, 3)), Some(w.now));
        let failure = w.health.failure.clone().unwrap();
        assert_eq!(failure.detail(), "ended with an error (exit code 3)");
    }

    /// A reader has the newest report, also when it is not stored yet, and never an older one.
    #[test]
    fn a_newer_report_goes_before_the_stored_values() {
        let stored = Health {
            memory_peak_mib: Some(3000),
            memory_peak_at: Some(50),
            measurements: Measurements {
                at: Some(100),
                memory_mib: Some(1),
                last_end: Some(7),
                ..Measurements::default()
            },
            ..Health::default()
        };
        let report = facts(|m| (m.memory_peak_mib, m.memory_peak_at) = (Some(3500), Some(110)));
        assert_eq!(stored.clone().with_report(&report, 99), stored);
        let now = stored.with_report(&report, 110);
        assert_eq!(
            (now.memory_peak_mib, now.memory_peak_at),
            (Some(3500), Some(110))
        );
        assert_eq!(now.measurements.at, Some(110));
        assert_eq!(now.measurements.last_end, Some(7), "what is counted stays");
        assert_ne!(now.measurements.memory_mib, Some(1));
    }

    /// A container before the daemon's runs again and again: in between nothing is wrong to see.
    #[test]
    fn a_crash_loop_lasts_while_its_container_runs_again() {
        let mut w = Watched::new();
        let crashed = waiting(Reason::CrashLoop);
        let again = DaemonInstanceStatus::new(Phase::Starting);
        for (after, status) in [(0, &crashed), (10, &again), (10, &crashed), (5, &again)] {
            w.now += after;
            assert_eq!(w.look(None, Some(status), None), NOTHING);
        }
        w.now += 5;
        assert_eq!(w.look(None, Some(&crashed), None).1, [CouldNotStart]);
        assert_eq!(w.look(None, Some(&again), None), NOTHING);
        assert_eq!(w.look(None, Some(&crashed), None), NOTHING, "the same");
    }

    /// Each attempt of a start has its own pod.
    #[test]
    fn the_next_attempt_that_finds_no_room_is_another_failure() {
        let mut w = Watched::new();
        w.row.state = WorkerState::Starting;
        w.row.step = Some(StartStep::Pod);
        let full = waiting(Reason::Unschedulable);
        assert_eq!(w.look(None, Some(&full), None).0, [NoRoom]);
        assert_eq!(w.look(None, Some(&full), None), NOTHING);
        w.row.attempts = 1;
        assert_eq!(w.look(None, Some(&full), None).0, [NoRoom]);
    }

    /// `worker_start_failed` tells of a start that ends in it (FR-005). A start that goes on has one
    /// message once its worker runs, whichever attempt it happened to.
    #[test]
    fn a_failure_while_it_starts_is_told_by_the_start_or_once_it_runs() {
        let mut w = Watched::new();
        w.row.state = WorkerState::Starting;
        w.row.step = Some(StartStep::Session);
        let kill = facts(|m| m.oom_kills = Some(1));
        assert_eq!(w.measure(&kill), (vec![OutOfMemory], vec![]));
        assert!(!w.health.failure.as_ref().unwrap().told);
        let held = w.health.clone();
        w.row.state = WorkerState::Running;
        assert_eq!(w.measure(&kill), (vec![], vec![OutOfMemory]));
        assert_eq!(w.measure(&kill), NOTHING, "told once");

        // The attempt failed of it and the next one runs: it is still told, once.
        w.health = held;
        w.row.state = WorkerState::Starting;
        w.row.step = None;
        w.row.attempts = 1;
        assert_eq!(w.measure(&kill), NOTHING, "between the attempts");
        w.row.step = Some(StartStep::Pod);
        let pull = waiting(Reason::ImagePull);
        assert_eq!(
            w.look(None, Some(&pull), None),
            (vec![CouldNotStart], vec![])
        );
        w.row.state = WorkerState::Running;
        w.row.step = None;
        assert_eq!(w.measure(&kill), (vec![], vec![OutOfMemory]));
        assert_eq!(w.measure(&kill), NOTHING, "told once");

        // Whatever a start waits for is its own message's matter.
        let mut w = Watched::new();
        w.row.state = WorkerState::Starting;
        w.row.step = Some(StartStep::Pod);
        let full = waiting(Reason::Unschedulable);
        assert_eq!(
            w.look(None, Some(&full), None),
            (vec![NoRoom], vec![]),
            "at once"
        );
        w.row.state = WorkerState::Running;
        let up = DaemonInstanceStatus::new(Phase::Ready);
        assert_eq!(w.look(None, Some(&up), None), NOTHING);
    }

    /// Every failure of a start that goes on is told: neither the wait for its next pod nor another
    /// failure, in the start or in the first look at the running worker, takes its place.
    #[test]
    fn a_failure_while_it_starts_is_not_lost_to_a_later_one() {
        let kill = facts(|m| m.oom_kills = Some(1));
        let mut w = Watched::new();
        w.row.state = WorkerState::Starting;
        w.row.step = Some(StartStep::Pod);
        assert_eq!(w.measure(&kill), (vec![OutOfMemory], vec![]));
        let pull = waiting(Reason::ImagePull);
        assert_eq!(w.look(None, Some(&pull), None).0, [CouldNotStart]);
        let ended = end_of(EndReason::Error, 1);
        assert_eq!(w.look(None, Some(&ended), Some(NOW)).0, [Error]);
        w.row.state = WorkerState::Running;
        let evicted = end_of(EndReason::Evicted, 137);
        assert_eq!(
            w.look(None, Some(&evicted), Some(NOW + 1)),
            (vec![Evicted], vec![OutOfMemory, Error, Evicted])
        );
        assert_eq!(w.health.failure.as_ref().unwrap().kind, Evicted);
        assert_eq!(w.look(None, Some(&evicted), Some(NOW + 1)), NOTHING);
    }

    /// Between two attempts there is still the pod of the one that is over.
    #[test]
    fn a_failure_between_two_attempts_is_the_earlier_ones() {
        let mut w = Watched::new();
        w.row.state = WorkerState::Starting;
        w.row.attempts = 1;
        let ended = end_of(EndReason::Error, 1);
        let _ = w.look(None, Some(&ended), Some(NOW));
        assert_eq!(w.health.failure.as_ref().unwrap().attempt, 0);
        w.row.step = Some(StartStep::Pod);
        let _ = w.look(None, Some(&ended), Some(NOW + 1));
        assert_eq!(w.health.failure.as_ref().unwrap().attempt, 1);
        w.row.state = WorkerState::Running;
        w.row.step = None;
        assert_eq!(w.look(None, Some(&ended), Some(NOW + 1)).1, [Error]);
    }

    /// `worker_unreachable` goes out in this look and carries the reason: the last one, when it
    /// belongs to this absence. Every other failure has its own message.
    #[test]
    fn a_failure_seen_when_the_worker_is_told_as_unreachable_has_no_message_of_its_own() {
        let status = end_of(EndReason::OutOfMemory, 137);
        for (told_away, told) in [
            (None, vec![OutOfMemory]),
            (Some(NOW - 180), vec![]),
            (Some(NOW - 179), vec![OutOfMemory]),
        ] {
            let mut w = Watched::new();
            // As long as it may be away; whether that is told now is not for this look to guess.
            w.row.unlinked_since = Some(NOW - 180);
            w.told_away = told_away;
            let seen = w.look(None, Some(&status), Some(NOW - 180));
            assert_eq!(seen, (vec![OutOfMemory], told), "{told_away:?}");
            assert!(w.health.failure.unwrap().told);
        }
        let mut w = Watched::new();
        w.told_away = Some(NOW - 180);
        let kill = facts(|m| m.oom_kills = Some(1));
        let ended = end_of(EndReason::Error, 1);
        let (seen, told) = w.look(Some(&kill), Some(&ended), Some(NOW + 1));
        assert_eq!((seen.len(), told), (2, vec![OutOfMemory]));
    }

    #[test]
    fn a_unit_that_is_over_is_left_alone() {
        let kill = facts(|m| m.oom_kills = Some(1));
        let mut w = Watched::new();
        w.row.over = Some(Over::Closed);
        assert_eq!(w.measure(&kill), NOTHING);
        let mut w = Watched::new();
        w.row.state = WorkerState::Releasing;
        assert_eq!(w.measure(&kill), NOTHING);
    }

    /// The status of a pod with this limit and this request (#3110).
    fn pod_with(limit: &str, request: Option<&str>) -> DaemonInstanceStatus {
        DaemonInstanceStatus {
            applied: Some(crate::fleet::daemon_instance::AppliedSettings {
                settings_hash: "h".into(),
                memory: limit.into(),
                memory_request: request.map(str::to_owned),
                cpu: "2".into(),
                cpu_request: None,
            }),
            ..DaemonInstanceStatus::new(Phase::Ready)
        }
    }

    impl Watched {
        /// The request that the one sighting of the look names.
        fn request(
            &mut self,
            facts: Option<&DaemonFacts>,
            status: Option<&DaemonInstanceStatus>,
        ) -> Option<String> {
            let ended_at = Some(self.now - 5);
            let sources = Sources {
                row: &self.row,
                facts: facts.map(|facts| (facts, self.now)),
                status,
                ended_at,
                now: self.now,
                linked: true,
                told_away: None,
                in_turn: false,
            };
            let found = look(&self.health, &sources).unwrap();
            self.health = found.health;
            assert_eq!(found.sightings.len(), 1);
            found.sightings[0].request_in_force.clone()
        }
    }

    /// FR-018: the daemon tells the limit alone; the request beside it is the listener's.
    #[test]
    fn what_the_daemon_measures_is_kept_with_the_request_of_its_pod() {
        let killed = |n| facts(|m| m.oom_kills = Some(n));
        let unknown = Some(REQUEST_UNKNOWN.to_owned());
        let mut w = Watched::new();
        assert_eq!(w.request(Some(&killed(1)), None), unknown, "no status yet");
        w.now += 10;
        let of_pod = pod_with("4Gi", Some("2Gi"));
        let two = Some("2Gi".to_owned());
        assert_eq!(w.request(Some(&killed(2)), Some(&of_pod)), two);
        w.now += 10;
        assert_eq!(
            w.request(Some(&killed(3)), None),
            two,
            "from the look before"
        );
        let high = facts(|m| {
            m.oom_kills = Some(3);
            m.memory_peak_mib = Some(4000);
            m.memory_peak_at = Some(NOW as u64);
        });
        w.now += 10;
        assert_eq!(w.request(Some(&high), None), two, "a peak");
        // The next pod has another limit, which the listener did not say yet.
        let mut other = killed(4);
        other.memory.as_mut().unwrap().limit_mib = 8192;
        w.now += 10;
        assert_eq!(w.request(Some(&other), None), unknown);
        // A request that is the limit is not named.
        let mut w = Watched::new();
        assert_eq!(
            w.request(Some(&killed(1)), Some(&pod_with("4Gi", None))),
            None
        );
        w.now += 10;
        assert_eq!(w.request(Some(&killed(2)), None), None);
        // Nor is there one of the processor.
        let busy = facts(|m| {
            m.oom_kills = Some(2);
            m.cpu_use_milli = Some(2000);
            m.cpu_high_since = Some((NOW - 100) as u64);
        });
        w.now += 10;
        assert_eq!(w.request(Some(&busy), Some(&of_pod)), None);
    }

    /// FR-018: an eviction for want of memory is a kind of its own, with one reason in messages.
    #[test]
    fn an_end_names_the_request_and_what_it_was_evicted_for() {
        let evicted = |for_memory, request: Option<&str>| {
            let mut status = end_of(EndReason::Evicted, 137);
            let end = status.last_termination.as_mut().unwrap();
            end.for_memory = for_memory;
            end.memory_request = request.map(str::to_owned);
            status
        };
        let mut w = Watched::new();
        let status = evicted(true, Some("2147483648"));
        assert_eq!(w.request(None, Some(&status)).as_deref(), Some("2Gi"));
        let failure = w.health.failure.clone().unwrap();
        assert_eq!(failure.kind, EvidenceKind::EvictedForMemory);
        assert_eq!(failure.kind.reason(), "evicted");
        assert!(failure.words().contains("for want of memory"));
        let mut w = Watched::new();
        assert_eq!(w.request(None, Some(&evicted(false, None))), None);
        assert_eq!(w.health.failure.unwrap().kind, Evicted);
        assert_eq!(OutOfMemory.reason(), "out_of_memory");
    }
}
