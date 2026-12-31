//! The hands of a worker's change to a pod of another size (#2996, FR-028 to FR-030, plan *Design* 3):
//! what the driver of its pod reads for the rules of [`micold_core::coordination::worker_resize`], and
//! how it asks the worker's daemon and suspends its instance. Every step is in the worker's row, so
//! the driver goes on from it after a restart.

use micold_core::coordination::message::NewMessage;
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::coordination::worker_pod::{Seen, SessionSeen, WorkerRecord, WorkerState};
use micold_core::coordination::worker_resize::{
    Confirmed, HeldSeen, HoldSeen, Resize, Size, SizesSeen,
};
use micold_core::coordination::worker_tuning::{memory_mib_of, EvidenceKind, WorkerFailure};
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::worker_settings::{
    effective_cpu, effective_cpu_request, effective_memory, effective_request, EffectiveSize,
    SizeOf,
};
use micold_core::fleet::daemon_instance::DaemonInstanceStatus;
use micold_core::platform::protocol::messages::HoldAnswer;
use serde_json::json;

use super::last_size;
use super::worker_diagnostics::Cluster;
use super::worker_pods::{of_worker, ref_of, text, WorkerPods};
use crate::coordination::service::CoordinationService;
use crate::fleet::provisioning::crd::KeepLastSizeError;

impl Cluster {
    /// The size that a worker's pod made now gets; `None` when one of both was not read.
    pub(super) fn in_force(&self) -> Option<Size> {
        self.values.as_ref()?;
        let template = self.template.as_ref()?;
        Some(Size {
            memory_mib: effective_memory(self.spec(), template)?.size >> 20,
            request_mib: effective_request(self.spec(), template)?.size >> 20,
            cpu_milli: effective_cpu(self.spec(), template)?.size,
            cpu_request_milli: effective_cpu_request(self.spec(), template)?,
        })
    }

    /// Which sizes of [`Self::in_force`] the project confirmed.
    fn confirmed(&self) -> Confirmed {
        let Some(template) = &self.template else {
            return Confirmed::default();
        };
        let of_project =
            |size: Option<EffectiveSize>| size.is_some_and(|s| s.of == SizeOf::Project);
        Confirmed {
            memory: of_project(effective_memory(self.spec(), template)),
            request: of_project(effective_request(self.spec(), template)),
            cpu: of_project(effective_cpu(self.spec(), template)),
        }
    }
}

/// Whether the size of its pods can decide something about `row` now.
fn is_of_interest(row: &WorkerRecord) -> bool {
    if row.is_without_pod() {
        return false;
    }
    match row.state {
        WorkerState::Running | WorkerState::Unreachable => true,
        WorkerState::Checking => matches!(row.resize, Resize::Suspending | Resize::Starting),
        WorkerState::Starting | WorkerState::Kept | WorkerState::Releasing => false,
    }
}

impl WorkerPods {
    /// Add to what was `seen` of `row`'s worker what its size decides on; the status of its instance,
    /// when that was read for it. One that runs well is looked at when `age` is zero. Whether its
    /// daemon holds is read in every state: no other call releases it.
    pub(super) async fn size_up(
        &self,
        row: &WorkerRecord,
        seen: &mut Seen,
        age: u32,
    ) -> Option<DaemonInstanceStatus> {
        let id = row.instance.as_deref()?;
        let facts = self.shared.upgrade()?.facts().of(id).map(|f| f.facts);
        let linked = seen.linked == Some(true);
        let holds = facts
            .as_ref()
            .filter(|f| linked && f.measured.resume_held == Some(true));
        seen.held = holds.map(|facts| HeldSeen {
            starts: facts.measured.pod_starts,
        });
        // One whose instance may be told to keep its last size is read in every state (#3079).
        let kept_size = row.flag_may_be_set();
        if !kept_size && !is_of_interest(row) {
            return None;
        }
        let killed = self.killed_under(row).await;
        (seen.killed_mib, seen.killed_at) = killed.unzip();
        let is_due = kept_size
            || row.resize != Resize::None
            || seen.held.is_some()
            || seen.linked == Some(false)
            || seen.killed_mib.is_some() && age == 0;
        if !is_due {
            return None;
        }
        let view = self.hands.template.instances.get(&instance_name(id)).await;
        let view = match view {
            Ok(view) => view?,
            Err(error) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: its instance was not read");
                return None;
            }
        };
        let mut sizes = SizesSeen::of(None, view.spec.suspended, view.status.as_ref());
        let killed = seen.killed_mib.is_some() || sizes.end.is_some_and(|end| end.out_of_memory);
        // What waits for room already goes by what its next pod asks for.
        let no_room = sizes.no_room && row.resize != Resize::WaitingForRoom;
        sizes.keeps_last = Some(view.spec.keep_last_size);
        // A choice ends once the value in force asks for no more than the last size.
        let choosing = row.choosing().is_some();
        if killed || no_room || choosing || seen.held.is_some() {
            let coordination = self.hands.coordination().ok()?;
            let cluster = Cluster::read(self, &coordination, &row.project).await;
            sizes.in_force = cluster.in_force();
            sizes.confirmed = cluster.confirmed();
        }
        sizes.limit_mib = facts.and_then(|facts| Some(facts.memory?.limit_mib));
        seen.sizes = Some(sizes);
        if row.resize == Resize::Holding && linked && seen.session.is_none() {
            seen.session = self.sessions(id).await;
        }
        view.status
    }

    /// The limit under which `row`'s worker was killed for want of memory, and when, when that is
    /// what it failed of last.
    async fn killed_under(&self, row: &WorkerRecord) -> Option<(u64, i64)> {
        let unit = row.unit.clone();
        let health = self
            .db(move |coordination| coordination.worker_evidence.health(&unit).map_err(text))
            .await;
        match health {
            Ok(health) => {
                let failure = health?.failure?;
                killed_mib(&failure).map(|limit| (limit, failure.at))
            }
            Err(error) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: its last failure was not read");
                None
            }
        }
    }

    /// Ask `row`'s daemon to begin no turn; `None` when it did not answer.
    pub(super) async fn hold_turns(&self, row: &WorkerRecord) -> Option<HoldSeen> {
        let daemon = row.instance.as_deref()?;
        match self.hands.directory().ok()?.hold_worker(daemon).await {
            Ok(Some(HoldAnswer::Held)) => Some(HoldSeen::Held),
            Ok(Some(HoldAnswer::Busy)) => Some(HoldSeen::Busy),
            // One from before #2996 cannot hold: what shows of its sessions has to do.
            Ok(None) => self.sessions(daemon).await.map(|session| match session {
                SessionSeen::InTurn => HoldSeen::Busy,
                SessionSeen::Idle | SessionSeen::Ended => HoldSeen::Held,
            }),
            Err(error) => {
                tracing::warn!(unit = row.unit, error = %error.message, "worker pod: it was not held");
                None
            }
        }
    }

    /// Tell `row`'s daemon that its sessions may work. It is asked again while it says that it holds.
    pub(super) async fn release_turns(&self, row: &WorkerRecord) {
        let (Some(daemon), Ok(directory)) = (row.instance.as_deref(), self.hands.directory())
        else {
            return;
        };
        if let Err(error) = directory.resume_worker(daemon).await {
            tracing::warn!(unit = row.unit, error = %error.message, "worker pod: it was not released");
        }
    }

    /// Tell `row`'s instance to make its next pod at the last size. One that the cluster
    /// definitely refuses takes the choice back (#3079 research R2); else it is asked again.
    pub(super) async fn keep_last_size(&self, row: &WorkerRecord) {
        let (Some(id), Some(choice)) = (row.instance.as_deref(), row.choosing()) else {
            return;
        };
        let instances = &self.hands.template.instances;
        match instances.set_keep_last_size(&instance_name(id), true).await {
            Ok(()) => {}
            Err(KeepLastSizeError::Unclear(error)) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: its last size was not asked for");
            }
            Err(KeepLastSizeError::Refused(error)) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: its last size was refused");
                let Ok(coordination) = self.hands.coordination() else {
                    return;
                };
                let taken = last_size::take_back(&coordination, &choice.by, &row.unit).await;
                if let Err(error) = taken {
                    tracing::warn!(unit = row.unit, error = %error.message, "worker pod: its choice stays");
                }
            }
        }
    }

    /// Tell `row`'s instance to make its pods at the size in force again. It is asked until seen.
    pub(super) async fn drop_last_size(&self, row: &WorkerRecord) {
        let Some(id) = row.instance.as_deref() else {
            return;
        };
        let instances = &self.hands.template.instances;
        let name = instance_name(id);
        if let Err(error) = instances.set_keep_last_size(&name, false).await {
            tracing::warn!(
                unit = row.unit,
                ?error,
                "worker pod: its last size is still kept"
            );
        }
    }

    /// Suspend `row`'s instance, or take that back. It is asked again until the cluster has it.
    pub(super) async fn suspend(&self, row: &WorkerRecord, is: bool) {
        let Some(id) = row.instance.as_deref() else {
            return;
        };
        let instances = &self.hands.template.instances;
        if let Err(error) = instances.set_suspended(&instance_name(id), is).await {
            tracing::warn!(
                unit = row.unit,
                is,
                ?error,
                "worker pod: not suspended or resumed"
            );
        }
    }
}

/// The limit of `failure`, in MiB, when it is a kill for want of memory.
pub(super) fn killed_mib(failure: &WorkerFailure) -> Option<u64> {
    let limit = failure.limit.as_deref()?;
    (failure.kind == EvidenceKind::OutOfMemory).then(|| memory_mib_of(limit))?
}

/// The one message that the next workspace of `new`'s worker, away since `old`, finds no room.
pub(super) fn waits_for_room(
    coordination: &CoordinationService,
    old: &WorkerRecord,
    new: &WorkerRecord,
) -> NewMessage {
    let since = old.unlinked_since.unwrap_or(new.updated_at);
    let size = new.cause_detail.as_deref().unwrap_or("more");
    let body = json!({
        "task": new.task,
        "ref": ref_of(coordination, new),
        "cause": format!(
            "its workspace has to start again and asks for more than before ({size}), for which the \
             cluster has no room now; nothing in it is lost"
        ),
        "next": "wait: you are told when it is back, and its conversation goes on then. Do not start \
                 its work again; tell the user, who can make room, take the value back or discard it; a \
                 user can also let it go on at its last size in the app, and no tool does that",
    });
    of_worker(
        new,
        &format!(
            "{}:{}:{since}",
            CoordinatorEvent::WorkerWaitingForRoom.as_str(),
            new.unit
        ),
        CoordinatorEvent::WorkerWaitingForRoom,
        "a worker waits for room for its larger workspace",
        &body,
    )
}
