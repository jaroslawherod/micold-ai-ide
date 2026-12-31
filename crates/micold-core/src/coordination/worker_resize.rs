//! A worker whose pod changes its size (#2996, FR-028 to FR-030, research R4 and R5): whether the
//! sessions of a daemon that started again in its pod may resume there, how a worker that ran out of
//! memory gets a pod with the memory in force after its turn, and when its next pod waits for room.
//! Pure, as the rest of [`super::worker_pod::step`], which asks here first.

use serde::{Deserialize, Serialize};

use super::coordinator_pod::text_enum;
use super::last_size;
use super::worker_pod::{
    relinked, unlinked, Bounds, Change, Effect, InstanceSeen, Seen, SessionSeen, Stepped,
    WorkerCause, WorkerRecord, WorkerState,
};
use super::worker_tuning::{cpu_value, memory_mib_of, memory_value};
use crate::fleet::daemon_instance::room::quota_counts_limit;
use crate::fleet::daemon_instance::spec::parse_cpu_milli;
use crate::fleet::daemon_instance::worker_settings::{
    effective_cpu, effective_cpu_request, effective_memory, effective_request,
};
use crate::fleet::daemon_instance::{
    AppliedSettings, DaemonInstanceStatus, DaemonTemplateSpec, EndReason, Phase, Reason,
    WorkerSettingsSpec,
};

/// How far a worker's change to a pod of another size is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Resize {
    /// None is under way.
    #[default]
    None,
    /// Its daemon started again in its pod and holds what ran there: nobody can say yet whether it
    /// may resume in this pod.
    Held,
    /// Its daemon is asked to begin no turn: the one that runs goes on to its end.
    Holding,
    /// Its instance is suspended; its pod is not gone yet.
    Suspending,
    /// Its next pod is on its way, and is told as back.
    Starting,
    /// Its next pod asks for more than the last one and finds no room.
    WaitingForRoom,
}

text_enum!(Resize {
    None => "none",
    Held => "held",
    Holding => "holding",
    Suspending => "suspending",
    Starting => "starting",
    WaitingForRoom => "waiting_for_room",
});

/// The size of a worker's pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    /// Its memory limit: whole MiB, which is all that a daemon can tell of it.
    pub memory_mib: u64,
    /// Its memory request, which is what a node or a quota has to have room for (#3110).
    pub request_mib: u64,
    /// Its processor limit, in thousandths of a core.
    pub cpu_milli: u64,
    /// Its processor request, which is what a node or a quota has to have room for (#3143).
    pub cpu_request_milli: u64,
}

/// The limits that the quota that refused a pod counts, so that room is counted by them too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counted {
    /// The memory limit (#3110).
    pub memory: bool,
    /// The processor limit (#3143).
    pub cpu: bool,
}

impl Size {
    /// The size that a pod made now gets by the project's values and the template.
    #[must_use]
    pub fn in_force(
        spec: Option<&WorkerSettingsSpec>,
        template: &DaemonTemplateSpec,
    ) -> Option<Self> {
        Some(Self {
            memory_mib: effective_memory(spec, template)?.size >> 20,
            request_mib: effective_request(spec, template)?.size >> 20,
            cpu_milli: effective_cpu(spec, template)?.size,
            cpu_request_milli: effective_cpu_request(spec, template)?,
        })
    }

    /// The size that the listener wrote.
    #[must_use]
    pub fn of(applied: &AppliedSettings) -> Option<Self> {
        let request = applied.memory_request.as_ref().unwrap_or(&applied.memory);
        let cpu_request = applied.cpu_request.as_ref().unwrap_or(&applied.cpu);
        Some(Self {
            memory_mib: memory_mib_of(&applied.memory)?,
            request_mib: memory_mib_of(request)?,
            cpu_milli: parse_cpu_milli(applied.cpu.trim())?.into(),
            cpu_request_milli: parse_cpu_milli(cpu_request.trim())?.into(),
        })
    }

    /// Whether it asks for more memory or more processor than `other`: the requests, and a limit
    /// only where the quota that refused it has it `counted` (#3110, #3143).
    #[must_use]
    pub fn asks_more_than(self, other: Self, counted: Counted) -> bool {
        self.request_mib > other.request_mib
            || self.cpu_request_milli > other.cpu_request_milli
            || (counted.memory && self.memory_mib > other.memory_mib)
            || (counted.cpu && self.cpu_milli > other.cpu_milli)
    }

    /// Its memory limit as a quantity.
    #[must_use]
    pub fn memory(self) -> String {
        memory_value(self.memory_mib)
    }

    /// The memory that has to be free for it, as a quantity: its request, or its limit where the
    /// quota that refused it has that `counted` (#3110).
    #[must_use]
    pub fn room(self, counted: Counted) -> String {
        memory_value(if counted.memory {
            self.memory_mib
        } else {
            self.request_mib
        })
    }

    /// Its processor limit as a quantity.
    #[must_use]
    pub fn cpu_limit(self) -> String {
        cpu_value(self.cpu_milli)
    }

    /// The processor that has to be free for it, as a quantity: its request, or its limit where the
    /// quota that refused it has that `counted` (#3143).
    #[must_use]
    pub fn cpu(self, counted: Counted) -> String {
        if counted.cpu {
            self.cpu_limit()
        } else {
            cpu_value(self.cpu_request_milli)
        }
    }
}

/// How the container of the pod that is there ended last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndSeen {
    /// It was killed for want of memory.
    pub out_of_memory: bool,
    /// How often its container had started again by then, this time included.
    pub restarts: u32,
}

/// Which sizes in force are values that the project confirmed; the template decides the others.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Confirmed {
    /// The memory limit.
    pub memory: bool,
    /// The memory request (#3110).
    pub request: bool,
    /// The processor.
    pub cpu: bool,
}

/// What the cluster says of the sizes of a worker's pods.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SizesSeen {
    /// What a pod made now gets; `None` when the template or the values were not read.
    pub in_force: Option<Size>,
    /// Which of it the project confirmed; nothing while its values were not read.
    pub confirmed: Confirmed,
    /// What the pod that was last bound to a node has.
    pub applied: Option<Size>,
    /// The memory limit that the daemon reads, for a pod whose size the listener does not say.
    pub limit_mib: Option<u64>,
    /// What the next one asks for, while none is bound.
    pub wanted: Option<Size>,
    /// A pod is there and bound to a node.
    pub bound: bool,
    /// The next one finds no node, or the quota refused it.
    pub no_room: bool,
    /// The limits that the quota that refused it counts.
    pub counted: Counted,
    /// The next one is kept away by something that room does not change.
    pub fails: bool,
    /// The instance is to have no pod.
    pub suspended: bool,
    /// It has none, for that.
    pub gone: bool,
    /// Its container ends again and again.
    pub crash_loop: bool,
    /// The last end of the container of the pod that is there.
    pub end: Option<EndSeen>,
    /// Whether the instance is told to keep its last size (#3079); `None` while it is not read.
    pub keeps_last: Option<bool>,
}

impl SizesSeen {
    /// The limits that count for a worker that waits for room. While no refusal is named, as after
    /// each change of a value, nobody knows yet whether a quota counts them, so both do.
    #[must_use]
    pub fn counted_in_wait(&self) -> Counted {
        Counted {
            memory: self.counted.memory || !self.no_room,
            cpu: self.counted.cpu || !self.no_room,
        }
    }

    /// What `status` says of an instance that is `suspended` or not, with the size `in_force` now.
    #[must_use]
    pub fn of(
        in_force: Option<Size>,
        suspended: bool,
        status: Option<&DaemonInstanceStatus>,
    ) -> Self {
        let Some(status) = status else {
            return Self {
                in_force,
                suspended,
                ..Self::default()
            };
        };
        let pod = status.pod_name.as_ref();
        let end = status.last_termination.as_ref();
        let reason = status.reason;
        Self {
            in_force,
            confirmed: Confirmed::default(),
            suspended,
            limit_mib: None,
            applied: status.applied.as_ref().and_then(Size::of),
            wanted: status.wanted.as_ref().and_then(Size::of),
            bound: pod.is_some() && status.wanted.is_none() && status.phase != Phase::Suspended,
            no_room: match reason {
                Some(Reason::Unschedulable) => true,
                Some(Reason::QuotaExceeded) => pod.is_none(),
                _ => false,
            },
            counted: {
                let refusal = status.message.as_deref();
                let refusal = refusal.filter(|_| reason == Some(Reason::QuotaExceeded));
                let counts =
                    |resource| refusal.is_some_and(|message| quota_counts_limit(message, resource));
                Counted {
                    memory: counts("memory"),
                    cpu: counts("cpu"),
                }
            },
            // The last two are said beside a pod that comes.
            keeps_last: None,
            fails: reason.is_some_and(|reason| {
                !reason.is_room()
                    && !matches!(reason, Reason::RolloutPending | Reason::StorageDrift)
            }),
            gone: suspended && status.phase == Phase::Suspended && pod.is_none(),
            crash_loop: reason == Some(Reason::CrashLoop),
            end: end
                .filter(|end| pod == Some(&end.pod_name))
                .map(|end| EndSeen {
                    out_of_memory: end.reason == EndReason::OutOfMemory,
                    restarts: end.restart_count,
                }),
        }
    }
}

/// Its daemon keeps its sessions from working.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldSeen {
    /// How often it started in its pod.
    pub starts: Option<u64>,
}

/// The answer of a daemon that was asked to begin no turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldSeen {
    /// None runs and none begins.
    Held,
    /// One runs.
    Busy,
}

/// Why a daemon goes on holding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Because {
    /// More memory is in force than its pod has, and nobody said yet why its daemon started again.
    ReasonUnknown,
    /// The project's values or the state of its pod were not read.
    NotRead,
}

impl Because {
    /// It in plain words.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::ReasonUnknown => {
                "a larger memory value waits, and it is not known yet why the workspace started \
                 again: it goes on when that is known, or when the value is taken back"
            }
            Self::NotRead => {
                "the project's values could not be read, so it is not known whether the workspace \
                 has the right size"
            }
        }
    }
}

/// What a daemon that holds is told (research R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Its sessions may work in this pod.
    Go,
    /// They get a new pod with the memory in force.
    Restart,
    /// Nothing yet, without a time limit.
    Wait(Because),
}

/// What the daemon that is `held` is told, by what is known now of the `sizes`.
#[must_use]
pub fn answer(held: HeldSeen, sizes: Option<&SizesSeen>) -> Answer {
    // Its first start in this pod: it holds because it was asked to, for a restart that came to
    // nothing.
    if held.starts.is_none_or(|starts| starts <= 1) {
        return Answer::Go;
    }
    let Some((in_force, pod_mib)) = sizes.and_then(SizesSeen::memory) else {
        return Answer::Wait(Because::NotRead);
    };
    if in_force.memory_mib <= pod_mib {
        return Answer::Go;
    }
    let of_this_start = |end: &EndSeen| {
        held.starts
            .is_some_and(|starts| u64::from(end.restarts) + 1 >= starts)
    };
    match sizes.and_then(|sizes| sizes.end).filter(of_this_start) {
        Some(end) if end.out_of_memory => Answer::Restart,
        Some(_) => Answer::Go,
        None => Answer::Wait(Because::ReasonUnknown),
    }
}

/// Whether a worker whose last failure was a kill for want of memory under `killed_mib`, in a pod
/// with `pod_mib`, starts again for the memory `in_force_mib` (FR-028). Not while the size of its
/// pod is unknown: its next pod would be started again, too.
#[must_use]
pub fn restarts_for(killed_mib: u64, pod_mib: Option<u64>, in_force_mib: u64) -> bool {
    killed_mib < in_force_mib && pod_mib.is_some_and(|pod| pod < in_force_mib)
}

impl SizesSeen {
    /// The size in force and the memory of the pod; `None` while one of them is unknown.
    fn memory(&self) -> Option<(Size, u64)> {
        let pod = self.applied.map(|pod| pod.memory_mib).or(self.limit_mib);
        Some((self.in_force?, pod?))
    }

    /// The size of a next pod that asks for more than the last one.
    fn larger(&self) -> Option<Size> {
        let wanted = self.wanted?;
        wanted
            .asks_more_than(self.applied?, self.counted)
            .then_some(wanted)
    }

    /// [`Self::larger`], when it is larger by a value that the project confirmed.
    fn larger_as_confirmed(&self) -> Option<Size> {
        let (wanted, applied, of) = (self.larger()?, self.applied?, self.confirmed);
        // A request that is the limit is as large as a confirmed limit made it.
        let of_limit = of.memory && wanted.request_mib == wanted.memory_mib;
        let request = (of.request || of_limit) && wanted.request_mib > applied.request_mib;
        let limit = of.memory && self.counted.memory && wanted.memory_mib > applied.memory_mib;
        // The processor request is never the project's own: it follows the confirmed limit, or
        // was cut to it before (#3143).
        let of_cpu_limit = of.cpu
            && (wanted.cpu_request_milli == wanted.cpu_milli
                || applied.cpu_request_milli == applied.cpu_milli);
        let cpu = of_cpu_limit && wanted.cpu_request_milli > applied.cpu_request_milli;
        let cpu_limit = of.cpu && self.counted.cpu && wanted.cpu_milli > applied.cpu_milli;
        (request || limit || cpu || cpu_limit).then_some(wanted)
    }
}

/// Whether the worker is to get a pod with the memory in force; `None` while that is not known.
fn wants_restart(record: &WorkerRecord, seen: &Seen) -> Option<Size> {
    let sizes = seen.sizes.as_ref()?;
    let (in_force, pod) = sizes.memory()?;
    let killed_here = sizes.end.filter(|end| end.out_of_memory).map(|_| pod);
    // A kill from before a choice of the last size does not count (#3079). The end of the pod that
    // runs is always later than that.
    let spared = seen
        .killed_at
        .is_some_and(|at| record.spares_kill(at, in_force.memory_mib));
    let killed = seen.killed_mib.filter(|_| !spared).or(killed_here)?;
    restarts_for(killed, Some(pod), in_force.memory_mib).then_some(in_force)
}

/// The transition of a worker that ran, where its size decides it; `None` leaves it to the rest.
pub(super) fn running(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Option<Stepped> {
    let linked = seen.linked == Some(true);
    match record.resize {
        Resize::Holding if linked => return Some(holding(record, seen, bounds)),
        Resize::Suspending => return Some(suspending(record, seen, bounds)),
        _ => {}
    }
    if let Some(held) = seen.held.filter(|_| linked) {
        return Some(held_back(record, seen, held));
    }
    let sizes = seen.sizes.as_ref();
    match (record.resize, seen.linked) {
        (Resize::None | Resize::Held | Resize::Holding, Some(false)) => {
            if sizes.is_some_and(|sizes| sizes.crash_loop) {
                if let Some(size) = wants_restart(record, seen) {
                    return Some(suspend(record, seen, size));
                }
            }
            Some(waiting_or_away(record, seen, bounds))
        }
        (Resize::None, Some(true)) if record.unlinked_since.is_none() => {
            wants_restart(record, seen)?;
            let holding = WorkerRecord {
                resize: Resize::Holding,
                ..record.clone()
            };
            Some(ask_to_hold(&holding, seen))
        }
        (Resize::Held, Some(true)) => {
            let goes_on = without_resize(record.clone());
            Some(relinked(&goes_on, seen, bounds))
        }
        (Resize::Starting, _) if sizes.is_some_and(|sizes| sizes.suspended) => {
            Some(Stepped::ask(record, Effect::Unsuspend))
        }
        (Resize::Starting, Some(false)) => Some(waiting_or_away(record, seen, bounds)),
        (Resize::Starting | Resize::WaitingForRoom, Some(true)) => Some(back(record, seen, bounds)),
        (Resize::WaitingForRoom, Some(false)) => Some(waiting(record, seen)),
        _ => None,
    }
}

/// Its daemon starts nothing by itself. For as long as that takes the worker is away, which is no
/// absence of its daemon.
fn held_back(record: &WorkerRecord, seen: &Seen, held: HeldSeen) -> Stepped {
    let answer = answer(held, seen.sizes.as_ref());
    if answer == Answer::Restart {
        if let Some((size, _)) = seen.sizes.as_ref().and_then(SizesSeen::memory) {
            return suspend(record, seen, size);
        }
    }
    let waits = WorkerRecord {
        unlinked_since: Some(record.unlinked_since.unwrap_or(seen.now)),
        online_at: None,
        resize: match record.resize {
            Resize::None => Resize::Held,
            under_way => under_way,
        },
        ..record.clone()
    };
    match answer {
        Answer::Go => Stepped::ask(&waits, Effect::Resume),
        Answer::Restart | Answer::Wait(_) => Stepped::stay(&waits),
    }
}

/// The turn that runs goes on to its end; the daemon says when none does.
fn holding(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    if record.unlinked_since.is_some() {
        return relinked(record, seen, bounds);
    }
    if seen.sizes.as_ref().and_then(SizesSeen::memory).is_none() {
        return Stepped::stay(record);
    }
    match (wants_restart(record, seen), seen.hold_answer) {
        (None, _) => Stepped::ask(&without_resize(record.clone()), Effect::Resume),
        (Some(size), Some(HoldSeen::Held)) => suspend(record, seen, size),
        (Some(_), Some(HoldSeen::Busy)) => Stepped::stay(record),
        (Some(_), None) => ask_to_hold(record, seen),
    }
}

fn ask_to_hold(record: &WorkerRecord, seen: &Seen) -> Stepped {
    if seen.session == Some(SessionSeen::InTurn) {
        Stepped::stay(record)
    } else {
        Stepped::ask(record, Effect::Hold)
    }
}

/// No turn runs in its pod, which ends now: the next one has the `size` in force.
fn suspend(record: &WorkerRecord, seen: &Seen, size: Size) -> Stepped {
    let record = WorkerRecord {
        resize: Resize::Suspending,
        resize_memory: Some(size.memory()),
        resize_cpu: Some(size.cpu_limit()),
        unlinked_since: Some(seen.now),
        online_at: None,
        ..record.clone()
    };
    Stepped::ask(&record, Effect::Suspend)
}

fn suspending(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    let away = seen.linked == Some(false);
    let mut stepped = if away {
        unlinked(record, seen, bounds)
    } else {
        Stepped::stay(record)
    };
    match &seen.sizes {
        Some(sizes) if !sizes.suspended => stepped.effects.push(Effect::Suspend),
        Some(sizes) if sizes.gone && away => {
            stepped.record.resize = Resize::Starting;
            stepped.record.unlinked_since = Some(seen.now);
            stepped.effects.push(Effect::Unsuspend);
        }
        _ => {}
    }
    stepped
}

/// Its pod is away: unreachable after the bound, or without room if that is why.
fn waiting_or_away(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    let away = unlinked(record, seen, bounds);
    // Its pod of the last size is on its way: it waits for no room (#3079).
    if record.choosing().is_some() {
        return away;
    }
    let larger = seen.sizes.as_ref().filter(|sizes| sizes.no_room);
    let larger = larger.and_then(|sizes| Some((sizes.larger_as_confirmed()?, sizes.counted)));
    match larger {
        Some((size, counted)) if away.record.state == WorkerState::Unreachable => Stepped {
            change: Some(Change::WaitingForRoom),
            ..Stepped::stay(&no_room_for(&away.record, seen, size, counted))
        },
        _ => away,
    }
}

fn no_room_for(record: &WorkerRecord, seen: &Seen, size: Size, counted: Counted) -> WorkerRecord {
    let words = format!("{}, {} CPU", size.room(counted), size.cpu(counted));
    WorkerRecord {
        resize: Resize::WaitingForRoom,
        resize_memory: Some(size.room(counted)),
        resize_cpu: Some(size.cpu(counted)),
        last_size: last_size::waits(record, seen),
        ..record.with_cause(WorkerCause::WaitingForRoom, Some(words))
    }
}

/// Its next pod waits for room for as long as it takes. Placed, no larger than the last one any
/// more, or kept away by something else, it is on its way like any other.
fn waiting(record: &WorkerRecord, seen: &Seen) -> Stepped {
    let Some(sizes) = &seen.sizes else {
        return Stepped::stay(record);
    };
    let counted = sizes.counted_in_wait();
    let not_larger = matches!((sizes.wanted, sizes.applied),
        (Some(wanted), Some(applied)) if !wanted.asks_more_than(applied, counted));
    let fails = sizes.fails && !sizes.no_room;
    if sizes.bound || not_larger || fails {
        // What waited was the request; what is under way is a pod with this limit.
        let next = sizes.wanted.or(sizes.applied.filter(|_| sizes.bound));
        return Stepped::stay(&WorkerRecord {
            resize_memory: next.map(Size::memory).or(record.resize_memory.clone()),
            resize_cpu: next.map(Size::cpu_limit).or(record.resize_cpu.clone()),
            state: WorkerState::Running,
            cause: None,
            cause_detail: None,
            resize: Resize::Starting,
            unlinked_since: Some(seen.now),
            ..record.clone()
        });
    }
    match sizes.larger() {
        Some(size) => Stepped::stay(&no_room_for(record, seen, size, sizes.counted)),
        None => Stepped::stay(&WorkerRecord {
            last_size: last_size::waits(record, seen),
            ..record.clone()
        }),
    }
}

/// Its new pod is linked. It is told as back also when nobody was told that it was away: its
/// session went on in another pod. A session that the pod's daemon did not resume by itself is
/// started here (#3080).
fn back(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    // Which size it is back in decides how a choice of its last one ended (#3079).
    if record.choosing().is_some() && !seen.sizes.as_ref().is_some_and(|sizes| sizes.bound) {
        return Stepped::stay(record);
    }
    let down = seen.session == Some(SessionSeen::Ended) && !seen.at_rest;
    let online = record.online_at.unwrap_or(seen.now);
    let waited = seen.now.saturating_sub(online);
    let gave_up =
        down && (seen.resume_failed.is_some() || waited >= bounds.resume.saturating_mul(2));
    if down && !gave_up && waited >= bounds.resume {
        let waits = WorkerRecord {
            online_at: Some(online),
            ..record.clone()
        };
        return Stepped::ask(&waits, Effect::ResumeSession);
    }
    let mut stepped = relinked(record, seen, bounds);
    if stepped.record.unlinked_since.is_none() {
        stepped.record = without_resize(stepped.record);
        if gave_up {
            let why = seen
                .resume_failed
                .clone()
                .or_else(|| Some("it was started and did not stay up".to_owned()));
            stepped.record = stepped.record.with_cause(WorkerCause::NotResumed, why);
        }
        stepped.change = Some(Change::Back {
            resumed: seen.resumed(),
        });
    }
    stepped
}

pub(super) fn without_resize(record: WorkerRecord) -> WorkerRecord {
    WorkerRecord {
        resize: Resize::None,
        resize_memory: None,
        resize_cpu: None,
        ..record
    }
}

/// The transition of a worker whose unit is over in the middle of a resize: its instance is not left
/// suspended, since what is unsaved in it is still to be read.
pub(super) fn over(record: &WorkerRecord, seen: &Seen) -> Option<Stepped> {
    let under_way = matches!(record.resize, Resize::Suspending | Resize::Starting);
    if !under_way || seen.instance == Some(InstanceSeen::Absent) {
        return None;
    }
    Some(match &seen.sizes {
        None => Stepped::stay(record),
        Some(sizes) if sizes.suspended => Stepped::ask(record, Effect::Unsuspend),
        Some(_) => Stepped::stay(&without_resize(record.clone())),
    })
}

/// `stepped` of a worker that starts or is over, with the go for its daemon when that holds: nothing
/// is decided about its size any more, and nothing that it has to do begins before.
pub(super) fn released(mut stepped: Stepped, was: &WorkerRecord, seen: &Seen) -> Stepped {
    if matches!(was.resize, Resize::Suspending | Resize::Starting) {
        return stepped;
    }
    if matches!(was.resize, Resize::Held | Resize::Holding) {
        stepped.record = without_resize(stepped.record);
    }
    if seen.linked == Some(true) && seen.held.is_some() {
        let begins = |effect: &Effect| {
            matches!(
                effect,
                Effect::StartSession | Effect::SendPrompt | Effect::RestartSession
            )
        };
        stepped.effects.retain(|effect| !begins(effect));
        stepped.effects.push(Effect::Resume);
    }
    stepped
}
