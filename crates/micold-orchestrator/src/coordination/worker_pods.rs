//! The driver of workers' pods (#2915, plan *Design* 1, 3 and 5): one task per `worker_pods` row
//! observes what there is of the worker, asks [`worker_pod::step`] what follows, stores the row with
//! everything that belongs to the same change in one transaction, and then acts. A task that is cut
//! off anywhere goes on from the row.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use micold_core::access::enroll::EnrollmentService;
use micold_core::coordination::board::Pool;
use micold_core::coordination::board::{Ending, MoveCause, Phase};
use micold_core::coordination::coordinator_pod::{PodState, TemplateSeen};
use micold_core::coordination::last_size::Stage;
use micold_core::coordination::message::NewMessage;
use micold_core::coordination::placement::{Candidate, PlacedRepository};
use micold_core::coordination::unit::{
    CoordinatorId, NewUnit, StoredUnit, UnitId, UnitRecord, UnitState,
};
use micold_core::coordination::worker_place::{still_quiet_on_hold, PodAt};
use micold_core::coordination::worker_pod::{
    step, Bounds, Change, CloneSeen, Effect, Failure, InstanceSeen, NoWorker, Over, Seen,
    SessionSeen, StartSeen, StartStep, TaskSeen, UnsavedSeen, WorkerCause, WorkerRecord,
    WorkerState,
};
use micold_core::coordination::worker_resize::Resize;
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::spec::Role as InstanceRole;
use micold_core::fleet::provisioning::{ProvisionState, Room, RoomWait, Step};
use micold_core::fleet::store::{CoordinatorStore as _, UnitStore as _};
use micold_core::platform::client_api::messages::{
    CloneReason, CloneState, Location, Project, SessionState, Snapshot,
};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_core::trackers::github_url::RepoIdentity;
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::unsaved::{ReadState, UnsavedWork, Why, SAVED_IDS};
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio_util::sync::{CancellationToken, DropGuard};

use super::beside_store::{Beside, LastStart};
use super::board::{change_beside, Projects};
use super::board_sessions;
use super::board_store::Loaded;
use super::daemons::{
    ListSessions as _, PodHost, RemoveWorktree as _, StartSession as _, WorkerDaemon as _,
};
use super::messages::event;
use super::pod_ports::{NewInstance, PodHands};
use super::queue::QueueEnv;
use super::reservations_store::SqlReservationStore;
use super::start_flow::{start_unit, StartOps as _, StartRefusal};
use super::worker_pods_store::{Inserted, PodWrite};
use super::worker_settings::SETTLE_LOOKS;
use crate::coordination::service::CoordinationService;
use crate::fleet::directory::InProcess;
use crate::fleet::link_start::{project_holding, LinkStartOps};
use crate::fleet::provisioned_store::{MadeFor, ProvisionedRow};
use crate::fleet::provisioning::crd::read_template_and_variables;
use crate::fleet::provisioning::worker_settings::{refer_to_settings, SettingsError};
use crate::fleet::provisioning::{ProvisioningService, PROVISIONED_ID_PREFIX};
use crate::platform::runtime::Shared;
use crate::workspaces::projects_store::{GoneProjects, ProjectRow, Reconcile};

/// The event of a start whose worker runs.
pub const STARTED_EVENT: &str = "worker_started";
/// The event of a start that ended without a worker.
pub const START_FAILED_EVENT: &str = "worker_start_failed";
/// The event of a start that found no room in the cluster.
pub const NO_ROOM_EVENT: &str = "worker_no_room";
/// The event of a closed worker whose pod is kept for its unsaved work.
pub const KEPT_EVENT: &str = "worker_kept";

/// The event of a worker whose daemon is away longer than the relink bound.
pub const UNREACHABLE_EVENT: &str = "worker_unreachable";
/// The event of a worker whose larger pod finds no room (#2996 FR-030).
pub const WAITING_EVENT: &str = "worker_waiting_for_room";
/// The event of an unreachable worker that is back.
pub const BACK_EVENT: &str = "worker_back";
/// The event of an unreachable worker whose pod was given back (#2968 FR-004).
pub const PUT_AWAY_EVENT: &str = "worker_put_away";
/// The event of a worker that ran and failed (#2996 FR-005).
pub const FAILED_EVENT: &str = "worker_failed";
/// The start-up script of the worker's project failed (#2996, FR-021).
pub const SCRIPT_FAILED_EVENT: &str = "worker_script_failed";
/// The event of a worker whose work is gone.
pub const LOST_EVENT: &str = "worker_lost";

/// How many transitions one look may make before the next one: more than any row has.
const STEPS: usize = 16;

/// Every how many polls the daemons without a worker are looked at, and how many polls the
/// instance of one has to go.
const ORPHAN_LOOKS: u32 = 15;

/// How long the template or the cluster may take to say how much room there is. Calls are answered
/// within 10 s (FR-033), and a read of the places holds up every other start.
const READ_LIMIT: Duration = Duration::from_secs(3);

/// How much longer than its daemon has for it the whole check of what is unsaved may take before a pod is
/// given back (#2968 FR-004).
const CHECK_MARGIN: Duration = Duration::from_secs(12);

/// The key of the one message of the start `start_id`.
pub(super) fn start_key(start_id: &str) -> String {
    format!("worker_start:{start_id}")
}

/// The key of the one message that the worker of `unit` is lost.
pub(super) fn lost_key(unit: &str) -> String {
    format!("{LOST_EVENT}:{unit}")
}

/// The pods of workers, where the backend makes them. Not installed anywhere else (FR-006).
pub struct WorkerPods {
    pub(super) hands: Arc<PodHands>,
    pub(super) shared: Weak<Shared>,
    runtime: tokio::runtime::Handle,
    pub(super) bounds: Bounds,
    poll: Duration,
    /// How long the whole check of what is unsaved may take.
    check_limit: Duration,
    /// Held while places are counted and taken (plan *Design* 2 and 6).
    place: tokio::sync::Mutex<()>,
    /// Held while a confirmed change is written to the cluster, or one is settled (#2996).
    pub(super) writes: tokio::sync::Mutex<()>,
    /// The rows that have a task, each with what wakes it.
    driven: Mutex<HashMap<String, Arc<Notify>>>,
    /// Cancelled when the orchestrator stops serving.
    stopped: CancellationToken,
}

/// A session that runs on the worker's daemon, for the row that waited for it.
#[derive(Debug, Clone)]
struct StartedAs {
    daemon: String,
    session: String,
}

/// What one look came to.
enum Looked {
    /// The row is gone.
    Over,
    /// Look again after the poll or when woken.
    Wait,
    /// It has no pod and nobody wants one: look again after a while or when woken (#2968).
    Rest,
    /// The row changed under this look: look again now.
    Again,
}

/// What a look carries to the next one.
#[derive(Default)]
pub(super) struct Memory {
    in_turn: bool,
    /// Whether an earlier look could tell if its daemon is linked.
    looked: bool,
    /// How many looks ago the instance's status was read (#2996).
    pub(super) status_age: u32,
    /// The report on the project's settings that was looked at (#2996).
    pub(super) reported: super::worker_evidence::Reported,
}

impl WorkerPods {
    /// The worker pods of `coordination`, made from the template of `provisioning`, and a task for every
    /// row that is stored. `None`, and nothing installed, where the backend makes no pods. The
    /// tasks end when the guard returned is dropped. Call it inside the runtime.
    pub fn install(
        shared: &Arc<Shared>,
        coordination: &Arc<CoordinationService>,
        directory: Weak<dyn PodHost>,
        provisioning: &Arc<ProvisioningService>,
        enrollment: Option<&Arc<EnrollmentService>>,
        poll: Duration,
        unsaved_wait: Duration,
    ) -> Option<DropGuard> {
        let template = provisioning.coordinator_template()?;
        let bounds = Bounds {
            relink: i64::try_from(template.relink_secs).unwrap_or(i64::MAX),
            ..Bounds::default()
        };
        let pods = Arc::new(Self {
            hands: PodHands::new(coordination, directory, provisioning, enrollment, template),
            shared: Arc::downgrade(shared),
            runtime: tokio::runtime::Handle::current(),
            bounds,
            poll,
            check_limit: unsaved_wait + CHECK_MARGIN,
            place: tokio::sync::Mutex::new(()),
            writes: tokio::sync::Mutex::new(()),
            driven: Mutex::default(),
            stopped: CancellationToken::new(),
        });
        let guard = pods.stopped.clone().drop_guard();
        coordination.set_worker_service(Arc::clone(&pods));
        pods.boot();
        pods.drop_settings(coordination.projects().rows.gone());
        pods.keep_settling();
        Some(guard)
    }

    /// A task for each stored row, and one for the daemons that belong to no row. It runs after `queue::boot`, which leaves the tasks they start.
    fn boot(self: &Arc<Self>) {
        let pods = Arc::clone(self);
        let boot = async move {
            loop {
                let read = pods
                    .db(|coordination| {
                        super::worker_place::fill_received(coordination)?;
                        coordination.worker_pods.list().map_err(text)
                    })
                    .await;
                match read {
                    Ok(rows) => {
                        rows.iter().for_each(|row| pods.drive(&row.unit));
                        break;
                    }
                    Err(error) => {
                        tracing::warn!(%error, "worker pods: the rows were not read on start");
                        tokio::time::sleep(pods.poll).await;
                    }
                }
            }
            let mut referred = false;
            loop {
                if !referred {
                    match pods.refer_to_settings().await {
                        Ok(()) => referred = true,
                        Err(error) => {
                            tracing::warn!(%error, "worker pods: not all refer to their project's values yet");
                        }
                    }
                }
                match pods.orphans().await {
                    Ok(ids) => {
                        for id in ids {
                            pods.release_orphan(&id).await;
                        }
                    }
                    Err(error) => {
                        tracing::warn!(%error, "worker pods: those without a worker were not read");
                    }
                }
                pods.expire_evidence().await;
                tokio::time::sleep(pods.poll * ORPHAN_LOOKS).await;
            }
        };
        let stopped = self.stopped.clone();
        self.runtime
            .spawn(async move { stopped.run_until_cancelled_owned(boot).await });
    }

    /// Give the instances from before #2996 the reference to their project's values. Each one made
    /// since has it, so one pass over all of them is enough.
    async fn refer_to_settings(&self) -> Result<(), String> {
        let workers = self
            .db(|coordination| {
                let rows = coordination.worker_pods.list().map_err(text)?.into_iter();
                let named = rows.filter_map(|row| {
                    let instance = instance_name(row.instance.as_deref()?);
                    Some((
                        instance,
                        coordination.worker_pods.settings_name(&row.project),
                    ))
                });
                Ok(named.collect::<Vec<_>>())
            })
            .await?;
        refer_to_settings(&*self.hands.template.instances, &workers).await
    }

    /// Delete in the cluster the values of every project that left the registry, deleted or empty
    /// and unplaced (`gone`), each tried again until it is done or the orchestrator stops. The
    /// object is named by the project's identity, so until then a project that was added again has
    /// the old values, and loses new ones: a confirmation has to wait while its project is in `gone`
    /// (ledger D27).
    fn drop_settings(self: &Arc<Self>, gone: Arc<GoneProjects>) {
        let pods = Arc::clone(self);
        let dropping = async move {
            loop {
                let mut left = false;
                for (project, told) in gone.next().await {
                    match pods.settings_deleted(&project).await {
                        Ok(()) => gone.done(&project, told),
                        Err(error) => {
                            left = true;
                            tracing::warn!(
                                project,
                                error,
                                "worker settings of a removed project are not deleted yet"
                            );
                        }
                    }
                }
                if left {
                    tokio::time::sleep(pods.poll).await;
                }
            }
        };
        let stopped = self.stopped.clone();
        self.runtime
            .spawn(async move { stopped.run_until_cancelled_owned(dropping).await });
    }

    /// Settle the writes of confirmed changes now, and then every 30 seconds, and look whether the open
    /// proposals still hold.
    fn keep_settling(self: &Arc<Self>) {
        let pods = Arc::clone(self);
        let settling = async move {
            loop {
                if let Err(error) = pods.settle_writes().await {
                    tracing::warn!(error, "worker settings: the writes were not settled");
                }
                if let Err(error) = pods.look_at_all().await {
                    tracing::warn!(error, "worker settings: the proposals were not looked at");
                }
                tokio::time::sleep(pods.poll * SETTLE_LOOKS).await;
            }
        };
        let stopped = self.stopped.clone();
        self.runtime
            .spawn(async move { stopped.run_until_cancelled_owned(settling).await });
    }

    async fn settings_deleted(&self, project: &str) -> Result<(), String> {
        let name = self
            .hands
            .coordination()?
            .worker_pods
            .settings_name(project);
        match self.hands.template.settings.delete(&name).await {
            Ok(()) | Err(SettingsError::NotFound) => Ok(()),
            Err(error) => Err(format!("{error:?}")),
        }
    }

    /// Give `unit`'s row its task, or wake the one it has.
    pub(super) fn drive(self: &Arc<Self>, unit: &str) {
        let wake = {
            let mut driven = self.driven.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(running) = driven.get(unit) {
                running.notify_one();
                return;
            }
            let wake = Arc::new(Notify::new());
            driven.insert(unit.to_owned(), Arc::clone(&wake));
            wake
        };
        let (pods, unit) = (Arc::clone(self), unit.to_owned());
        let driving = async move {
            let mut memory = Memory::default();
            loop {
                match pods.look(&unit, &mut memory).await {
                    Looked::Over => break,
                    Looked::Again => {}
                    Looked::Wait => {
                        let _ = tokio::time::timeout(pods.poll, wake.notified()).await;
                    }
                    Looked::Rest => {
                        let rest = pods.poll * ORPHAN_LOOKS;
                        let _ = tokio::time::timeout(rest, wake.notified()).await;
                    }
                }
            }
            let mut driven = pods.driven.lock().unwrap_or_else(PoisonError::into_inner);
            driven.remove(&unit);
        };
        let stopped = self.stopped.clone();
        self.runtime
            .spawn(async move { stopped.run_until_cancelled_owned(driving).await });
    }

    /// Run `work` on the stores, off the runtime.
    pub(super) async fn db<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Arc<CoordinationService>) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let coordination = self.hands.coordination()?;
        tokio::task::spawn_blocking(move || work(&coordination))
            .await
            .map_err(text)?
    }

    /// The template as a start reads it, in time for its answer.
    pub(super) async fn template(&self) -> TemplateSeen {
        self.template_and_variables().await.0
    }

    /// [`Self::template`], and the names of the variables it gives a pod (#3060).
    pub(super) async fn template_and_variables(&self) -> (TemplateSeen, Vec<String>) {
        let template = &self.hands.template;
        let read = read_template_and_variables(&*template.api, &template.name);
        let read = tokio::time::timeout(READ_LIMIT, read).await;
        read.unwrap_or((TemplateSeen::NotRead, Vec::new()))
    }

    /// The places of the template and its instances in the cluster now, read in time for an answer;
    /// the error is the log's.
    pub(super) async fn cluster(&self) -> Result<super::worker_pods_store::Cluster, String> {
        self.cluster_within(READ_LIMIT).await
    }

    async fn cluster_within(
        &self,
        limit: Duration,
    ) -> Result<super::worker_pods_store::Cluster, String> {
        tokio::time::timeout(limit, self.hands.cluster())
            .await
            .unwrap_or_else(|_| Err("the cluster did not answer in time".to_owned()))
    }

    /// Take a place for the accepted `row` and start its task, waiting no longer than `until`.
    pub(super) async fn place(
        self: &Arc<Self>,
        row: WorkerRecord,
        until: super::worker_calls::Until,
    ) -> Result<Inserted, CoordinatorCallError> {
        let unread = |error: String| {
            tracing::warn!(%error, "worker pods: the places could not be read");
            super::worker_calls::unreadable()
        };
        // Each has its own bound: the start before this one may have waited for the same cluster,
        // which may answer now.
        let place = tokio::time::timeout(until.at_most(READ_LIMIT), self.place.lock());
        let _one_at_a_time = place
            .await
            .map_err(|_| unread("another start holds them".to_owned()))?;
        let read = self.cluster_within(until.at_most(READ_LIMIT));
        let cluster = read.await.map_err(unread)?;
        let unit = row.unit.clone();
        let inserted = self
            .db(move |coordination| {
                if there_is_one(coordination, &row)? {
                    return Ok(None);
                }
                let env = coordination.queue_env();
                let kept = || super::queue::kept_host_room(&env, row.task.as_deref());
                let kept = coordination.queue.with_cluster(&cluster, kept);
                let kept = kept.transpose().map_err(|e| e.message)?;
                if let Some(title) = kept.and_then(|mut kept| kept.remove(&Pool::Pods)) {
                    return Ok(Some(Inserted::KeptForFirst(title)));
                }
                let inserted = coordination.worker_pods.insert(&row, &cluster);
                inserted.map(Some).map_err(text)
            })
            .await
            .map_err(super::queue::internal)?
            .ok_or_else(|| {
                super::queue::refusal(
                    "worktree_exists",
                    "a worker on this branch of the project is there already",
                )
            })?;
        if inserted == Inserted::Done {
            self.drive(&unit);
        }
        Ok(inserted)
    }

    /// Run `work` until it succeeds, every poll. It is waited for as long as a call has time, and
    /// goes on after that.
    pub(super) async fn until_stored(
        self: &Arc<Self>,
        work: impl Fn(&CoordinationService) -> Result<(), CoordinatorCallError> + Send + Sync + 'static,
    ) {
        let (pods, work) = (Arc::clone(self), Arc::new(work));
        let trying = async move {
            loop {
                let work = Arc::clone(&work);
                match pods
                    .db(move |coordination| work(coordination).map_err(told))
                    .await
                {
                    Ok(()) => break,
                    Err(error) => {
                        tracing::warn!(%error, "worker pods: a change was not stored: it is tried again");
                    }
                }
                tokio::time::sleep(pods.poll).await;
            }
            if let Ok(coordination) = pods.hands.coordination() {
                coordination.messages_changed();
            }
        };
        let stopped = self.stopped.clone();
        let trying = self
            .runtime
            .spawn(async move { stopped.run_until_cancelled_owned(trying).await });
        let _ = tokio::time::timeout(READ_LIMIT / 3, trying).await;
    }

    /// No place is taken while the guard is held (plan *Design* 6).
    pub(super) async fn place_lock(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.place.lock().await
    }

    /// Whether a session on `row`'s daemon is in a turn, as far as it shows.
    pub(super) async fn in_turn(&self, row: &WorkerRecord) -> bool {
        let (Some(daemon), Ok(directory)) = (row.instance.as_deref(), self.hands.directory())
        else {
            return false;
        };
        sessions_of(&directory.list().await, daemon) == Some(SessionSeen::InTurn)
    }

    /// Stop the start of `instance` that may be in flight, so its release does not wait for it.
    pub(super) fn cancel_start(&self, instance: &str) {
        if let Ok(provisioning) = self.hands.provisioning() {
            provisioning.supervisor().cancel(instance);
        }
    }

    /// The daemon link, acting for `coordinator`: what a worker is handed is handed in its name.
    fn directory_for(&self, coordinator: &str) -> Result<InProcess, String> {
        let shared = self
            .shared
            .upgrade()
            .ok_or("the orchestrator is stopping")?;
        let services = shared.services().cloned();
        Ok(InProcess::new(shared)
            .with_services(services)
            .acting_as(format!("coordinator:{coordinator}")))
    }

    async fn look(self: &Arc<Self>, unit: &str, memory: &mut Memory) -> Looked {
        let id = unit.to_owned();
        let row = self
            .db(move |coordination| coordination.worker_pods.get(&id).map_err(text))
            .await;
        let mut row = match row {
            Ok(Some(row)) => row,
            Ok(None) => return Looked::Over,
            Err(error) => {
                tracing::warn!(unit, %error, "worker pod: the row was not read");
                return Looked::Wait;
            }
        };
        let mut started = None;
        let mut seen = self.observe(&row, memory, &mut started).await;
        let status = self.size_up(&row, &mut seen, memory.status_age).await;
        self.measure(&row, &seen, status, memory).await;
        for _ in 0..STEPS {
            let stepped = step(&row, &seen, &self.bounds);
            if stepped.record != row || stepped.change.is_some() {
                let change = stepped.change;
                match self
                    .store(&row, &stepped.record, change, started.clone())
                    .await
                {
                    Ok(true) if change == Some(Change::Released) => return Looked::Over,
                    Ok(true) => {}
                    Ok(false) => return Looked::Again,
                    Err(error) => {
                        tracing::warn!(unit, %error, "worker pod: a change was not stored");
                        return Looked::Wait;
                    }
                }
                row = stepped.record;
            }
            (seen.start, seen.prompt_sent, seen.unsaved) = (None, false, None);
            (seen.turn_ended, seen.hold_answer) = (false, None);
            seen.resume_failed = None;
            let mut fed = false;
            for effect in stepped.effects {
                if effect == Effect::TakePlace {
                    if self.take_place(&row).await {
                        return Looked::Again;
                    }
                    continue;
                }
                fed |= self.perform(&row, effect, &mut seen, &mut started).await;
            }
            if !fed {
                break;
            }
        }
        let rests = row.pod == PodAt::Away && row.wanted_since.is_none();
        if rests && row.state == WorkerState::Kept && !row.flag_may_be_set() {
            return Looked::Rest;
        }
        Looked::Wait
    }

    /// What there is of `row`'s worker, as far as its state asks for it.
    async fn observe(
        &self,
        row: &WorkerRecord,
        memory: &mut Memory,
        started: &mut Option<StartedAs>,
    ) -> Seen {
        let now = || {
            let tenant = self.hands.coordination();
            tenant.map_or(row.updated_at, |t| t.now())
        };
        let next = format!("{PROVISIONED_ID_PREFIX}{}", uuid::Uuid::new_v4().simple());
        let mut seen = Seen::nothing(now(), &next);
        let coordinator = row.coordinator.clone();
        let unit = row.unit.clone();
        let (deleted, lost) = (row.over == Some(Over::Deleted), row.is_lost());
        let of_task = row.clone();
        let asked = self
            .db(move |coordination| {
                if deleted {
                    // The call that deleted it may have been cut off before its unit ended.
                    super::worker_calls::stop_deleted(coordination, &unit).map_err(told)?;
                }
                if lost {
                    let env = coordination.queue_env();
                    let env = env.message_env();
                    super::messages::close_questions_of(&env, &coordinator, &unit).map_err(told)?;
                }
                let runtime = coordination
                    .coordinator_runtime
                    .get(&coordinator)
                    .map_err(text)?;
                let removed = match runtime {
                    Some(row) => matches!(row.state, PodState::Removing | PodState::Removed),
                    None => coordination
                        .coordinators
                        .get(&CoordinatorId::new(coordinator))
                        .map_err(text)?
                        .is_none(),
                };
                let units = coordination.units.units().map_err(text)?;
                let unit = units.iter().find(|u| u.record.id.as_str() == unit);
                let closed = unit.is_some_and(|u| u.record.state == UnitState::Done);
                let at_rest =
                    unit.is_some_and(|u| u.is_parked() || u.record.state != UnitState::Running);
                let by_person = super::worker_place::has_person(&of_task, &units);
                let task = super::worker_place::task_seen(coordination, &of_task, &units)?;
                Ok((removed, closed, at_rest, by_person, task))
            })
            .await;
        match asked {
            Ok((removed, closed, at_rest, by_person, task)) => {
                (seen.by_person, seen.task) = (by_person, task);
                seen.coordinator_removed = removed;
                seen.unit_closed = closed;
                seen.at_rest = at_rest;
            }
            Err(error) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: its coordinator was not read");
            }
        }
        if let Some(id) = &row.instance {
            seen.instance = self.instance(id).await;
            seen.linked = self.hands.linked(id).await;
            // Dated by the link: an older time would count what went by meanwhile as unlinked.
            seen.now = now();
            seen.first_look = !memory.looked;
            memory.looked |= seen.linked.is_some();
            let ran = !matches!(row.state, WorkerState::Starting | WorkerState::Releasing);
            // One without a pod is no longer linked, whatever is still said of its daemon (#2968).
            let unlinked = seen.linked != Some(true) || row.pod == PodAt::Away;
            if ran && unlinked && self.emptied(id).await {
                seen.instance = Some(InstanceSeen::Absent);
            }
            self.look_at_place(row, id, &mut seen).await;
        }
        if row.state == WorkerState::Starting && (row.instance.is_none() || row.step.is_none()) {
            seen.template = self.template().await;
            if row.attempts > 0 {
                match self.hold().await {
                    Ok(hold) => seen.hold = hold,
                    // Without the places nothing is made.
                    Err(error) => {
                        tracing::warn!(unit = row.unit, %error, "worker pod: the places were not read");
                        seen.template = TemplateSeen::NotRead;
                    }
                }
            }
        }
        let Some(daemon) = row
            .instance
            .as_deref()
            .filter(|_| seen.linked == Some(true))
        else {
            return seen;
        };
        match (row.state, row.step) {
            (WorkerState::Starting, Some(StartStep::Clone)) => {
                (seen.clone, seen.received) = self.cloned(row, daemon).await.unzip();
            }
            (WorkerState::Starting, Some(at @ (StartStep::Workspace | StartStep::Session))) => {
                seen.start = self.session_there(row, daemon, at, started).await;
            }
            (WorkerState::Running | WorkerState::Unreachable, _)
                if row.unlinked_since.is_some()
                    || row.cause.as_deref() == Some(WorkerCause::NotResumed.key())
                    || row.is_without_pod()
                    || matches!(seen.task, Some(TaskSeen::OnHold | TaskSeen::Parked)) =>
            {
                self.session_seen(daemon, memory, &mut seen).await;
            }
            (WorkerState::Checking | WorkerState::Kept, _) => {
                self.session_seen(daemon, memory, &mut seen).await;
            }
            _ => {}
        }
        seen
    }

    /// Add to `seen` what the session on `daemon` does, and whether a turn ended since the last look.
    async fn session_seen(&self, daemon: &str, memory: &mut Memory, seen: &mut Seen) {
        let session = self.sessions(daemon).await;
        let in_turn = session == Some(SessionSeen::InTurn);
        seen.turn_ended = memory.in_turn && !in_turn;
        memory.in_turn = in_turn;
        seen.session = session;
    }

    /// Start the session of `row`'s unit in its conversation; `Err` says why it did not start.
    async fn resume_session(&self, row: &WorkerRecord) -> Result<(), String> {
        let daemon = row.instance.as_deref().ok_or("it has no workspace")?;
        let unit = row.unit.clone();
        let session = self
            .db(move |coordination| {
                let units = coordination.units.units().map_err(text)?;
                let unit = units.into_iter().find(|u| u.record.id.as_str() == unit);
                Ok(unit.and_then(|unit| unit.session_id))
            })
            .await?
            .ok_or("its session is not recorded")?;
        let directory = self.directory_for(&row.coordinator)?;
        let started = directory.start_session(daemon, &session).await;
        match started.map_err(|error| error.message)? {
            "failed" | "idle" => Err("its start did not leave it running".to_owned()),
            _ => Ok(()),
        }
    }

    /// The sessions on `daemon`, as [`sessions_of`] tells them.
    pub(super) async fn sessions(&self, daemon: &str) -> Option<SessionSeen> {
        let directory = self.hands.directory().ok()?;
        sessions_of(&directory.list().await, daemon)
    }

    /// Whether the volume of a worker that ran is gone (FR-024): with its instance `id`, without
    /// it, or for an empty one, which the listener reports when the daemon had enrolled.
    async fn emptied(&self, id: &str) -> bool {
        let Ok(provisioning) = self.hands.provisioning() else {
            return false;
        };
        match provisioning.row(id).await {
            Ok(Some(row)) => match &row.state {
                ProvisionState::Failed { failure } if failure.cause == "volume_replaced" => true,
                _ => self.hands.gone(id).await,
            },
            // Without its row only [`Self::instance`] can tell.
            Ok(None) | Err(_) => false,
        }
    }

    /// Whether a coordinator that needs a pod goes before the next attempt of a worker.
    async fn hold(&self) -> Result<bool, String> {
        let cluster = self.cluster().await?;
        self.db(move |coordination| {
            let book = coordination.worker_pods.book(&cluster).map_err(text)?;
            Ok(book.hold())
        })
        .await
    }

    /// Instance `id` as its row and the cluster say. It is absent once neither has it.
    async fn instance(&self, id: &str) -> Option<InstanceSeen> {
        let row = self.hands.provisioning().ok()?.row(id).await.ok()?;
        if let Some(row) = row {
            return Some(instance_seen(&row));
        }
        let left = self.hands.template.instances.get(&instance_name(id)).await;
        match left {
            Ok(None) => Some(InstanceSeen::Absent),
            // Nothing in it is anybody's work before its session ran; it is removed like a failed one.
            Ok(Some(_)) => Some(InstanceSeen::Failed(Failure::Counted(
                WorkerCause::Failed,
                None,
            ))),
            Err(error) => {
                tracing::warn!(id, %error, "worker pod: its instance was not read");
                None
            }
        }
    }

    /// The registry's row of `row`'s project.
    async fn project(&self, row: &WorkerRecord) -> Result<ProjectRow, String> {
        let identity = row.project.clone();
        self.db(move |coordination| {
            let rows = coordination.projects().rows.list().map_err(text)?;
            rows.into_iter()
                .find(|r| r.identity == identity)
                .ok_or_else(|| "the project left the registry".to_owned())
        })
        .await
    }

    /// The repositories of `row`'s project on `daemon`, with their labels.
    async fn cloned(&self, row: &WorkerRecord, daemon: &str) -> Option<(CloneSeen, Vec<String>)> {
        let project = self.project(row).await.ok()?;
        let directory = self.directory_for(&row.coordinator).ok()?;
        let snapshot = directory.list().await;
        let mut all = CloneSeen::Listed;
        let placed = super::placing::placed_of(&project);
        let labels = placed.iter().map(|r| r.label.clone()).collect();
        for repository in placed {
            let Some(there) = project_holding(&snapshot.projects, daemon, &repository) else {
                all = CloneSeen::Absent;
                continue;
            };
            match clone_of(there, &repository.label) {
                Some(CloneSeen::UnderWay) if all == CloneSeen::Listed => all = CloneSeen::UnderWay,
                Some(CloneSeen::UnderWay) => {}
                Some(failed) => return Some((failed, labels)),
                None => match directory.list_branches(daemon, &there.id).await {
                    // A clone of a repository without a commit succeeds, and has no branch to
                    // start from.
                    Ok(branches) if branches.is_empty() => {
                        let empty = format!("repository {} has no commit yet", repository.label);
                        return Some((CloneSeen::Empty(empty), labels));
                    }
                    Ok(_) => {}
                    Err(_) if all == CloneSeen::Listed => all = CloneSeen::UnderWay,
                    Err(_) => {}
                },
            }
        }
        Some((all, labels))
    }

    /// The session that an earlier look started for `row`, or its worktree without one.
    async fn session_there(
        &self,
        row: &WorkerRecord,
        daemon: &str,
        at: StartStep,
        started: &mut Option<StartedAs>,
    ) -> Option<StartSeen> {
        let project = self.project(row).await.ok()?;
        let snapshot = self.hands.directory().ok()?.list().await;
        let (location, session) = work_of(row, daemon, &project, &snapshot);
        if let Some(session) = session {
            *started = Some(StartedAs {
                daemon: daemon.to_owned(),
                session,
            });
            return Some(StartSeen::Runs);
        }
        (location.is_some() && at == StartStep::Workspace).then_some(StartSeen::WorktreeMade)
    }

    /// Store the change from `old` to `new` with all that belongs to it: `false` when the row is
    /// in another state by now.
    async fn store(
        &self,
        old: &WorkerRecord,
        new: &WorkerRecord,
        change: Option<Change>,
        started: Option<StartedAs>,
    ) -> Result<bool, String> {
        let (old, new) = (old.clone(), new.clone());
        let stored = self
            .db(move |coordination| {
                store_change(coordination, &old, new, change, started).map_err(told)
            })
            .await?;
        self.tell(stored.1).await;
        Ok(stored.0)
    }

    /// Type what a change told, and show it.
    pub(super) async fn tell(&self, pointers: Vec<super::messages::Pointer>) {
        let (Ok(coordination), Ok(directory)) = (self.hands.coordination(), self.hands.directory())
        else {
            return;
        };
        coordination.messages_changed();
        if pointers.is_empty() {
            return;
        }
        let handle = self.runtime.clone();
        let typed = tokio::task::spawn_blocking(move || {
            let left = super::coordinator_calls::deliver_pointers(
                &coordination,
                &*directory,
                &handle,
                &pointers,
            );
            coordination.outbox.park(coordination.now(), left);
        });
        if let Err(error) = typed.await {
            tracing::warn!(%error, "worker pod: a pointer was not typed");
        }
    }

    /// Carry out `effect`: whether it told something that the next step reads from `seen`.
    async fn perform(
        &self,
        row: &WorkerRecord,
        effect: Effect,
        seen: &mut Seen,
        started: &mut Option<StartedAs>,
    ) -> bool {
        match effect {
            Effect::MakeInstance(id) => self.make(row, id).await,
            Effect::ResumeInstance(id) => {
                self.hands.start_instance(&id).await;
            }
            Effect::GiveBack => {
                if let Some(id) = &row.instance {
                    self.hands.stop_instance(id).await;
                    self.hang_up(id);
                }
            }
            Effect::BringBack => {
                let id = row.instance.as_deref().unwrap_or_default();
                if self.hands.start_instance(id).await {
                    // What is left of the last attempt says nothing of this one.
                    seen.instance = Some(InstanceSeen::Starting);
                    return true;
                }
            }
            Effect::RestartSession => self.restart_session(row).await,
            // The look does it: the row changes with it.
            Effect::TakePlace => {}
            Effect::Remove(id) => self.remove(&id).await,
            Effect::Revoke(id) => {
                seen.revoked = self.revoke(id).await;
                return seen.revoked;
            }
            Effect::Clone => self.clone_missing(row).await,
            Effect::StartSession => {
                seen.start = self.start_session(row, started).await;
                return seen.start.is_some();
            }
            Effect::SendPrompt => {
                seen.prompt_sent = self.brief(row, started.as_ref()).await;
                return seen.prompt_sent;
            }
            Effect::Hold => {
                seen.hold_answer = self.hold_turns(row).await;
                return seen.hold_answer.is_some();
            }
            Effect::Resume => self.release_turns(row).await,
            Effect::ResumeSession => {
                seen.resume_failed = self.resume_session(row).await.err();
                return seen.resume_failed.is_some();
            }
            Effect::Suspend => self.suspend(row, true).await,
            Effect::Unsuspend => self.suspend(row, false).await,
            Effect::KeepLastSize => self.keep_last_size(row).await,
            Effect::DropLastSize => self.drop_last_size(row).await,
            Effect::EndSession => {
                if seen.task == Some(TaskSeen::OnHold) {
                    self.look_again(row, seen).await;
                    if !still_quiet_on_hold(seen) {
                        return false;
                    }
                }
                if let Some(daemon) = &row.instance {
                    self.end_sessions(daemon).await;
                }
            }
            Effect::Check => {
                let Some(unsaved) = self.unsaved(row).await else {
                    return false;
                };
                seen.unsaved = Some(unsaved);
                self.look_again(row, seen).await;
                return true;
            }
        }
        false
    }

    /// Insert the provisioned row of instance `id` and start it. One that is there is started.
    async fn make(&self, row: &WorkerRecord, id: String) {
        let coordinator = row.coordinator.clone();
        let creator = self
            .db(move |coordination| {
                let record = coordination
                    .coordinators
                    .get(&CoordinatorId::new(coordinator));
                Ok(record.map_err(text)?.and_then(|c| c.creator))
            })
            .await;
        let creator = match creator {
            Ok(creator) => creator.unwrap_or_else(|| "coordinator".to_owned()),
            Err(error) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: not made yet");
                return;
            }
        };
        let new = NewInstance {
            name: daemon_name(row, &id),
            id: id.clone(),
            made_for: MadeFor::Worker {
                coordinator: row.coordinator.clone(),
            },
            created_by: creator,
        };
        if let Err(error) = self.hands.insert_row(new).await {
            tracing::warn!(unit = row.unit, ?error, "worker pod: not made yet");
            return;
        }
        self.hands.start_instance(&id).await;
    }

    /// End what still waits for the daemon of instance `id`, which was stopped: what comes back for
    /// it is a new process, and a lost link alone leaves a request waiting out its deadline (#3190).
    fn hang_up(&self, id: &str) {
        if let (Some(shared), Ok(daemon)) = (self.shared.upgrade(), WireDaemonId::new(id)) {
            shared.hub().end_link(&daemon);
        }
    }

    /// Take back what the worker's session was handed, and delete the instance with its volume.
    async fn remove(&self, id: &str) {
        if let Some(shared) = self.shared.upgrade() {
            shared.handovers().forget_daemon(id);
        }
        if !self.hands.release_row(id).await {
            return;
        }
        // The row may be gone while the instance is not: its deletion failed, or was cut off.
        let (instances, name) = (&self.hands.template.instances, instance_name(id));
        if let Ok(Some(_)) = instances.get(&name).await {
            if let Err(error) = instances.delete(&name).await {
                tracing::warn!(id, ?error, "worker pod: its instance was not deleted");
            }
        }
    }

    /// Refuse the daemon of the gone instance `id` for good, and drop its projects.
    async fn revoke(&self, id: String) -> bool {
        if !self
            .hands
            .revoke_daemon(&id, "the worker's pod was removed")
            .await
        {
            return false;
        }
        let dropped = self
            .db(move |coordination| {
                coordination
                    .projects()
                    .rows
                    .reconcile(&id, &[], Reconcile::Full)
                    .map_err(text)
            })
            .await;
        if let Err(error) = &dropped {
            tracing::warn!(%error, "worker pod: its projects were not dropped");
        }
        dropped.is_ok()
    }

    /// Ask the worker's daemon for each repository that it does not have.
    async fn clone_missing(&self, row: &WorkerRecord) {
        let (Ok(project), Ok(directory), Some(daemon)) = (
            self.project(row).await,
            self.directory_for(&row.coordinator),
            row.instance.as_deref(),
        ) else {
            return;
        };
        let snapshot = directory.list().await;
        for repository in super::placing::placed_of(&project) {
            if project_holding(&snapshot.projects, daemon, &repository).is_some() {
                continue;
            }
            let Some(repo) = clone_source(&project, &repository) else {
                continue;
            };
            if let Err(error) = directory.add_project_url(daemon, &repo).await {
                tracing::warn!(unit = row.unit, error = %error.message, "worker pod: a clone was not begun");
            }
        }
    }

    /// Make the worktree and the session with the start path every worker takes, this daemon its
    /// only candidate. `None`: another start of the unit is still under way.
    async fn start_session(
        &self,
        row: &WorkerRecord,
        started: &mut Option<StartedAs>,
    ) -> Option<StartSeen> {
        let daemon = row.instance.clone()?;
        let project = self.project(row).await.ok()?;
        // No unit is recorded yet that says which project and task the first order is for.
        let directory = self
            .directory_for(&row.coordinator)
            .ok()?
            .working_for(row.project.clone())
            .for_task(row.task.clone());
        let directory = Arc::new(directory);
        let snapshot = directory.list().await;
        if !listed(&daemon, &project, &snapshot) {
            // A daemon that linked again tells what it has a moment later. One that never does is
            // given up when its clone would be.
            let since = row.online_at.unwrap_or(row.updated_at);
            let waited = self.hands.coordination().ok()?.now().saturating_sub(since);
            return (waited >= self.bounds.clone)
                .then(|| StartSeen::Failed("its daemon does not list the repository".to_owned()));
        }
        let (location, session) = work_of(row, &daemon, &project, &snapshot);
        if let Some(session) = session {
            // Started by a look that was cut off before it was stored.
            *started = Some(StartedAs { daemon, session });
            return Some(StartSeen::Runs);
        }
        if let Some(location) = location {
            // A start that was cut off left it: nobody worked in it.
            let (at, of) = (location.id.clone(), location.project_id.clone());
            if let Err(error) = directory.remove_worktree(&daemon, &of, &at).await {
                return Some(StartSeen::Failed(scrubbed(
                    &error.message,
                    &daemon,
                    "worker",
                )));
            }
        }
        let placed = super::placing::placed_of(&project);
        let handle = self.runtime.clone();
        let (branch, key) = (
            row.branch.clone(),
            format!("{} / {}", row.project, row.worktree),
        );
        let (asked, session) = (daemon.clone(), row.session.clone());
        let task = row.task.clone();
        let made = self
            .db(move |coordination| {
                let reservations = SqlReservationStore::new(
                    Arc::clone(&coordination.reservations_db),
                    Default::default(),
                );
                let ops = LinkStartOps::new(
                    directory,
                    handle,
                    snapshot.projects,
                    crate::fleet::directory::provider_id(
                        micold_core::sessions::session::AiCli::ClaudeCode,
                    ),
                    None,
                )
                .with_flow(match &task {
                    Some(task) => coordination.flows.handed(task).map_err(text)?,
                    None => None,
                });
                ops.prepare_session(&session);
                let only = [alone(asked, &placed)];
                Ok(start_unit(
                    &reservations,
                    &ops,
                    &only,
                    &placed,
                    &key,
                    &branch,
                    coordination.now(),
                ))
            })
            .await;
        match made {
            Ok(Ok(made)) => {
                *started = Some(StartedAs {
                    daemon: made.daemon,
                    session: made.session,
                });
                Some(StartSeen::Runs)
            }
            Ok(Err(StartRefusal::InFlight)) => None,
            Ok(Err(StartRefusal::NoCapacity { .. })) => Some(StartSeen::Failed(
                "its worktree or its session could not be made".to_owned(),
            )),
            Ok(Err(StartRefusal::TooOld(cause) | StartRefusal::FlowRefused(cause))) => {
                Some(StartSeen::Failed(cause))
            }
            Ok(Err(StartRefusal::Store(error))) | Err(error) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: its session was not started");
                None
            }
        }
    }

    /// Hand the worker its first prompt: whether it has it. A task that is gone has none.
    async fn brief(&self, row: &WorkerRecord, started: Option<&StartedAs>) -> bool {
        let (task, unit) = (row.task.clone(), row.unit.clone());
        let read = self
            .db(move |coordination| {
                let session = coordination
                    .units
                    .units()
                    .map_err(text)?
                    .into_iter()
                    .find(|u| u.record.id.as_str() == unit)
                    .and_then(|u| u.session_id);
                let Some(id) = task else {
                    return Ok((None, session));
                };
                let Some(task) = coordination.queue.get(&id).map_err(text)? else {
                    return Ok((None, session));
                };
                let prompt = super::operations::start_task::prompt_of(coordination, &task);
                let prompt = prompt.map_err(text)?;
                Ok((Some(prompt), session))
            })
            .await;
        let (prompt, session) = match read {
            Ok((Some(prompt), session)) => (prompt, session),
            Ok((None, _)) => return true,
            Err(error) => {
                tracing::warn!(unit = row.unit, %error, "worker pod: its brief was not read");
                return false;
            }
        };
        let session = session.or_else(|| started.map(|s| s.session.clone()));
        let (Some(session), Some(daemon)) = (session, row.instance.as_deref()) else {
            return false;
        };
        let Ok(directory) = self.hands.directory() else {
            return false;
        };
        let sent = directory.send_prompt(daemon, &session, &prompt);
        if let Err(error) = sent.await {
            tracing::warn!(unit = row.unit, error = %error.message, "worker pod: the brief was not typed");
            return false;
        }
        true
    }

    /// Stop every session on the worker's `daemon`.
    async fn end_sessions(&self, daemon: &str) {
        let Ok(directory) = self.hands.directory() else {
            return;
        };
        let snapshot = directory.list().await;
        let live = on_daemon(&snapshot, daemon)
            .filter(|s| !matches!(s.state, SessionState::Stopped | SessionState::Error));
        for session in live {
            if let Err(error) = directory.stop_session(daemon, &session.id).await {
                tracing::warn!(daemon, error = %error.message, "worker pod: a session was not stopped");
            }
        }
    }

    /// The newest heads of the pull requests seen on GitHub, of `project` when it is known.
    async fn saved(&self, project: Option<String>) -> Vec<String> {
        let read = self.db(move |coordination| {
            let mut seen = coordination.prs.list(None).map_err(text)?;
            seen.retain(|m| project.as_ref().is_none_or(|p| m.project == *p));
            seen.sort_by_key(|m| std::cmp::Reverse(m.read_at));
            let heads = seen.into_iter().filter_map(|m| m.record.head);
            Ok(heads.take(SAVED_IDS).collect())
        });
        // Without them a merged pull request looks unsaved, which keeps the pod.
        read.await.unwrap_or_default()
    }

    /// The daemons that were made for workers and belong to none (FR-021): the insert of the row
    /// was cut off, or the store was restored from a backup.
    pub(super) async fn orphans(&self) -> Result<Vec<String>, String> {
        let provisioned = self.hands.provisioning()?.of_workers().await;
        let mut made = BTreeSet::from_iter(provisioned.map_err(text)?);
        for (_, view) in self.hands.template.instances.list().await? {
            let ours = view.spec.template_ref.name == self.hands.template.name;
            if ours && view.spec.role == InstanceRole::Worker {
                made.insert(view.spec.daemon_id);
            }
        }
        self.db(move |coordination| {
            for row in coordination.worker_pods.list().map_err(text)? {
                row.instance.map(|id| made.remove(&id));
            }
            for unit in coordination.units.units().map_err(text)? {
                if unit.record.state != UnitState::Done {
                    made.remove(&unit.daemon);
                }
            }
            Ok(made.into_iter().collect())
        })
        .await
    }

    /// What the worker's daemon `id` without a row has that is saved nowhere else.
    pub(super) async fn unsaved_on(&self, id: &str) -> UnsavedWork {
        let Ok(directory) = self.hands.directory() else {
            return UnsavedWork::unknown(Why::Offline);
        };
        let saved = self.saved(None).await;
        directory.check_unsaved_work(id, Vec::new(), saved).await
    }

    /// Release `id`, a worker's daemon without a row, once no turn runs in it and nothing in it is
    /// unsaved. Anything else leaves it in the owner's list of daemons, where it can be removed.
    async fn release_orphan(&self, id: &str) {
        let Ok(directory) = self.hands.directory() else {
            return;
        };
        if self.hands.linked(id).await != Some(true) {
            return;
        }
        // A daemon whose sessions cannot be told may be in a turn.
        match sessions_of(&directory.list().await, id) {
            None | Some(SessionSeen::InTurn) => return,
            Some(SessionSeen::Idle | SessionSeen::Ended) => {}
        }
        self.end_sessions(id).await;
        let work = self.unsaved_on(id).await;
        if !work.is_empty() {
            tracing::warn!(id, ?work.why, "a worker's daemon that belongs to no worker is kept");
            return;
        }
        self.release_daemon(id).await;
    }

    /// Remove instance `id`, wait until it is gone, and refuse its daemon from then on.
    pub(super) async fn release_daemon(&self, id: &str) {
        for _ in 0..ORPHAN_LOOKS {
            self.remove(id).await;
            if self.instance(id).await == Some(InstanceSeen::Absent) {
                self.revoke(id.to_owned()).await;
                return;
            }
            tokio::time::sleep(self.poll).await;
        }
    }

    /// What `row`'s daemon has that is saved nowhere else: of the repositories that it was given
    /// (#2968 FR-003), and of every other one that was added there.
    pub(super) async fn unsaved_work(&self, row: &WorkerRecord) -> UnsavedWork {
        let (Some(daemon), Ok(directory)) = (row.instance.as_deref(), self.hands.directory())
        else {
            return UnsavedWork::unknown(Why::Offline);
        };
        let saved = self.saved(Some(row.project.clone())).await;
        // One that left the registry has no repositories there, and those it gave stay to be read.
        let project = self.project(row).await.ok();
        let snapshot = directory.list().await;
        let asked = super::worker_place::received_on(row, project.as_ref(), &snapshot, daemon);
        let Some(asked) = asked else {
            return UnsavedWork::unknown(match self.hands.linked(daemon).await {
                Some(true) => Why::GitFailed,
                _ => Why::Offline,
            });
        };
        directory.check_unsaved_work(daemon, asked, saved).await
    }

    /// [`Self::unsaved_work`] as a step reads it; `None` once the volume that is read is gone,
    /// which the next look acts on.
    async fn unsaved(&self, row: &WorkerRecord) -> Option<UnsavedSeen> {
        let work = tokio::select! {
            work = tokio::time::timeout(self.check_limit, self.unsaved_work(row)) => work,
            () = self.volume_goes(row) => return None,
        };
        let work = work.unwrap_or_else(|_| UnsavedWork::unknown(Why::Offline));
        Some(match work.read {
            _ if work.is_empty() => UnsavedSeen::Nothing,
            ReadState::Read => UnsavedSeen::Left(json!(work).to_string()),
            ReadState::Unknown => UnsavedSeen::Unknown(json!(work).to_string()),
        })
    }

    /// Return once `row`'s daemon is unlinked and its volume is gone. A lost link only parks its
    /// requests, so one that waits for that daemon would wait out its deadline (#3185).
    async fn volume_goes(&self, row: &WorkerRecord) {
        let Some(id) = row.instance.as_deref() else {
            return std::future::pending().await;
        };
        loop {
            tokio::time::sleep(self.poll).await;
            if self.hands.linked(id).await != Some(true) && self.emptied(id).await {
                return;
            }
        }
    }
}

/// Whether a worker works, or starts to, under the ref of `row`.
fn there_is_one(coordination: &CoordinationService, row: &WorkerRecord) -> Result<bool, String> {
    let live = coordination.units.live_unit(&row.project, &row.worktree);
    if live.map_err(text)?.is_some() {
        return Ok(true);
    }
    let rows = coordination.worker_pods.list().map_err(text)?;
    Ok(rows.iter().any(|r| {
        r.state == WorkerState::Starting && r.project == row.project && r.worktree == row.worktree
    }))
}

pub(super) fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(super) fn told(error: CoordinatorCallError) -> String {
    format!("{}: {}", error.code, error.message)
}

/// `detail` without the daemon's id: a coordinator reads it (#2778 FR-013).
pub(super) fn scrubbed(detail: &str, daemon: &str, of: &str) -> String {
    detail
        .replace(&instance_name(daemon), &format!("the {of}'s pod"))
        .replace(daemon, &format!("the {of}'s daemon"))
}

/// Where a new daemon clones `repository` of `project` from: its URL, or, when none was entered,
/// the remote that the project is named by.
pub(super) fn clone_source(
    project: &ProjectRow,
    repository: &PlacedRepository,
) -> Option<RepoIdentity> {
    let row = std::slice::from_ref(project);
    let url = super::pr_watch::repository_url_of(&project.identity, &repository.label, row)?;
    RepoIdentity::from_project_identity(&ProjectIdentity::from_remote_url(&url)?)
}

/// The worker's own daemon as a start sees it: it has every repository, and room.
fn alone(daemon: String, placed: &[PlacedRepository]) -> Candidate {
    Candidate {
        daemon,
        healthy: true,
        current_version: true,
        headroom: true,
        load: 0,
        placements: placed.iter().map(|r| r.id.clone()).collect(),
        clonable: Default::default(),
        git_author: Some(true),
    }
}

/// The name of the daemon `id` of `row` in the owner's list: unique by the end of its id.
fn daemon_name(row: &WorkerRecord, id: &str) -> String {
    let project = micold_core::workspaces::repository::identity_label(&row.project);
    let clean: String = format!("worker {project} {}", row.worktree)
        .chars()
        .filter(|c| !c.is_control())
        .take(70)
        .collect();
    let end = id.strip_prefix(PROVISIONED_ID_PREFIX).unwrap_or(id);
    format!("{clean} {}", end.get(..8).unwrap_or(end))
}

/// The instance of `row` as its provisioning goes.
fn instance_seen(row: &ProvisionedRow) -> InstanceSeen {
    if row.state == ProvisionState::Stopped && row.attempt == 0 {
        // Inserted and never started: the orchestrator stopped in between.
        return InstanceSeen::Failed(Failure::Interrupted);
    }
    let clean = |detail: &str| Some(scrubbed(detail, &row.id, "worker"));
    match &row.state {
        ProvisionState::Starting {
            waiting: Some(RoomWait { room, detail }),
            ..
        } => InstanceSeen::Waiting(room_cause(*room), detail.as_deref().and_then(clean)),
        ProvisionState::Starting {
            step: Step::AwaitLink,
            ..
        } => InstanceSeen::Placed,
        ProvisionState::Starting { .. } => InstanceSeen::Starting,
        ProvisionState::Running => InstanceSeen::Running,
        ProvisionState::Failed { failure } => {
            let detail = clean(&failure.reason);
            InstanceSeen::Failed(match failure.cause.as_str() {
                "listener_not_running" => Failure::ListenerNotRunning,
                "interrupted" => Failure::Interrupted,
                "no_room_place" => Failure::NoRoom(WorkerCause::NoPlace, detail),
                "no_room_node" => Failure::NoRoom(WorkerCause::NoNode, detail),
                "no_room_quota" => Failure::NoRoom(WorkerCause::Quota, detail),
                "link_timeout" => Failure::Counted(WorkerCause::NotOnline, detail),
                "image_pull" => Failure::Counted(WorkerCause::Image, detail),
                "storage_failed" => Failure::Counted(WorkerCause::Storage, detail),
                _ => Failure::Counted(WorkerCause::Failed, detail),
            })
        }
        ProvisionState::VersionMismatch { .. } => InstanceSeen::Failed(Failure::Unsupported(Some(
            "its daemon has a version that is not supported".to_owned(),
        ))),
        ProvisionState::Stopped | ProvisionState::Stopping | ProvisionState::Removing => {
            InstanceSeen::Failed(Failure::Counted(
                WorkerCause::Failed,
                Some("its daemon does not start".to_owned()),
            ))
        }
    }
}

fn room_cause(room: Room) -> WorkerCause {
    match room {
        Room::Place => WorkerCause::NoPlace,
        Room::Node => WorkerCause::NoNode,
        Room::Quota => WorkerCause::Quota,
    }
}

/// How the clone of `project`, the repository `label`, goes; `None` when it is there.
fn clone_of(project: &Project, label: &str) -> Option<CloneSeen> {
    Some(match project.clone.as_ref()? {
        CloneState::Cloning { .. } => CloneSeen::UnderWay,
        CloneState::Failed {
            reason: CloneReason::NotFoundOrNoAccess,
            ..
        } => CloneSeen::Refused(format!(
            "repository {label} does not exist, or its token gives no access to it"
        )),
        CloneState::Failed { reason, .. } => CloneSeen::BrokenOff(match reason {
            CloneReason::Unreachable => format!("the host of repository {label} did not answer"),
            CloneReason::DiskFull => {
                format!("the volume is too small for repository {label}")
            }
            _ => format!("the clone of repository {label} broke off"),
        }),
    })
}

/// Whether `snapshot` has every repository of `project` on `daemon`, with its checkouts.
fn listed(daemon: &str, project: &ProjectRow, snapshot: &Snapshot) -> bool {
    let has = |r: &PlacedRepository| {
        let there = project_holding(&snapshot.projects, daemon, r);
        there.is_some_and(|p| snapshot.locations.iter().any(|l| l.project_id == p.id))
    };
    super::placing::placed_of(project).iter().all(has)
}

/// The location of `row`'s branch on `daemon`, and the session in it.
fn work_of<'s>(
    row: &WorkerRecord,
    daemon: &str,
    project: &ProjectRow,
    snapshot: &'s Snapshot,
) -> (Option<&'s Location>, Option<String>) {
    let mine: BTreeSet<&str> = super::placing::placed_of(project)
        .iter()
        .filter_map(|r| project_holding(&snapshot.projects, daemon, r))
        .map(|p| p.id.as_str())
        .collect();
    let location = snapshot
        .locations
        .iter()
        .find(|l| mine.contains(l.project_id.as_str()) && !l.is_default && l.branch == row.branch);
    let session = location.and_then(|l| {
        let mut sessions = snapshot.sessions.iter();
        sessions
            .find(|s| s.location_id == l.id)
            .map(|s| s.id.clone())
    });
    (location, session)
}

/// The sessions that `snapshot` places on `daemon`.
fn on_daemon<'s>(
    snapshot: &'s Snapshot,
    daemon: &str,
) -> impl Iterator<Item = &'s micold_core::platform::client_api::messages::Session> {
    let projects: BTreeSet<&str> = snapshot
        .projects
        .iter()
        .filter(|p| p.daemon_id == daemon)
        .map(|p| p.id.as_str())
        .collect();
    let locations: BTreeSet<&str> = snapshot
        .locations
        .iter()
        .filter(|l| projects.contains(l.project_id.as_str()))
        .map(|l| l.id.as_str())
        .collect();
    snapshot
        .sessions
        .iter()
        .filter(move |s| locations.contains(s.location_id.as_str()))
}

/// The sessions of a worker's daemon as one: a turn in any of them is a turn. `None` when one
/// cannot be told, or the daemon has listed nothing yet.
fn sessions_of(snapshot: &Snapshot, daemon: &str) -> Option<SessionSeen> {
    if !snapshot.projects.iter().any(|p| p.daemon_id == daemon) {
        return None;
    }
    let mut all = SessionSeen::Ended;
    for session in on_daemon(snapshot, daemon) {
        match board_sessions::state_of(session) {
            board_sessions::Seen::Unknown => return None,
            board_sessions::Seen::Live { idle: false } | board_sessions::Seen::Starting => {
                all = SessionSeen::InTurn;
            }
            board_sessions::Seen::Live { idle: true } if all == SessionSeen::Ended => {
                all = SessionSeen::Idle;
            }
            board_sessions::Seen::Live { idle: true } | board_sessions::Seen::Down => {}
        }
    }
    Some(all)
}

/// `project / worktree` of `row`, as its coordinator names it.
pub(super) fn ref_of(coordination: &CoordinationService, row: &WorkerRecord) -> String {
    ref_at(coordination, &row.project, &row.worktree)
}

/// `project / worktree` as the coordinator reads it, of the project with this identity. **Blocking.**
pub(super) fn ref_at(coordination: &CoordinationService, project: &str, worktree: &str) -> String {
    let name = coordination
        .projects()
        .rows
        .list()
        .ok()
        .and_then(|rows| rows.into_iter().find(|r| r.identity == project))
        .map_or_else(
            || super::coordinator_calls::display_name(project, ""),
            |r| super::coordinator_calls::display_name(&r.identity, &r.name),
        );
    format!("{name} / {worktree}")
}

/// The message of `row`'s start that ended without a worker, for `cause` in plain words.
pub(super) fn start_failed(
    coordination: &CoordinationService,
    row: &WorkerRecord,
    cause: &str,
) -> NewMessage {
    let body = json!({
        "task": row.task,
        "ref": ref_of(coordination, row),
        "cause": cause,
        "attempts": row.attempts,
        "next": "it is not announced again: start it again when the cause is cured",
    });
    event(
        &row.coordinator,
        None,
        None,
        &start_key(&row.start_id),
        START_FAILED_EVENT,
        "a worker did not start",
        &body.to_string(),
    )
}

/// What `row` says of its last failure, for a coordinator.
pub(super) fn cause_text(row: &WorkerRecord) -> String {
    let cause = row.cause.as_deref().and_then(WorkerCause::parse);
    let words = match cause {
        Some(WorkerCause::NotOnline) => "its pod was not ready in time",
        Some(WorkerCause::Image) => "the image of its pod could not be pulled",
        Some(WorkerCause::Storage) => "its pod got no volume",
        Some(WorkerCause::CloneBrokenOff) => "the clone broke off",
        Some(WorkerCause::CloneTimeout) => "the clone took too long",
        Some(WorkerCause::CloneRefused) => "the repository refused the clone",
        Some(WorkerCause::RepositoryEmpty) => "the repository is empty",
        Some(WorkerCause::NoTemplate) => "the template makes no pods for workers",
        Some(WorkerCause::RetentionKeep) => "the template keeps the volumes of workers",
        Some(WorkerCause::NoPlace) => "a coordinator is waiting for room",
        Some(WorkerCause::NoNode) => "no node of the cluster has room for its pod",
        Some(WorkerCause::Quota) => "the quota of the cluster is used up",
        Some(WorkerCause::ListenerNotRunning) => "the service that makes pods is not running",
        Some(WorkerCause::Revoked) => "its daemon was revoked",
        Some(WorkerCause::WaitingForRoom) => "its next pod is larger and finds no room",
        Some(WorkerCause::NotResumed) => "its session did not resume",
        // The last two belong to a worker that has run, whose messages say it themselves.
        Some(WorkerCause::Failed | WorkerCause::Unreachable | WorkerCause::Lost) | None => {
            "its pod failed"
        }
    };
    match &row.cause_detail {
        Some(detail) => format!("{words}: {detail}"),
        None => words.to_owned(),
    }
}

/// Beside the row of a worker that is lost: its unit stops and its coordinator is told once. The
/// mark of its item follows from the row.
pub(super) fn tell_lost(
    coordination: &CoordinationService,
    beside: &mut Beside,
    row: &WorkerRecord,
) {
    beside.stop = Some(row.unit.clone());
    let cause = match row.confirmed_by {
        Some(_) => "a user discarded its workspace",
        None => "its workspace is gone",
    };
    let body = json!({
        "task": row.task,
        "ref": ref_of(coordination, row),
        "branch": row.branch,
        "cause": format!("{cause}: its work that was not pushed is lost"),
        "next": "it is not started again by itself: look at what was pushed to its branch, close \
                 its unit with close_unit, which ends the task, and enqueue the rest of its work \
                 again",
    });
    beside.messages.push(of_worker(
        row,
        &lost_key(&row.unit),
        LOST_EVENT,
        "a worker is lost with its unpushed work",
        &body,
    ));
}

/// The message `kind` about the worker of `row`, stored once under `key`.
pub(super) fn of_worker(
    row: &WorkerRecord,
    key: &str,
    kind: &str,
    subject: &str,
    body: &Value,
) -> NewMessage {
    let unit = Some(row.unit.as_str());
    event(
        &row.coordinator,
        None,
        unit,
        key,
        kind,
        subject,
        &body.to_string(),
    )
}

/// The change from `old` to `new` with the unit, the item and the message that belong to it, in
/// one transaction: whether it was stored, and the pointers to type. **Blocking.**
fn store_change(
    coordination: &CoordinationService,
    old: &WorkerRecord,
    new: WorkerRecord,
    change: Option<Change>,
    started: Option<StartedAs>,
) -> Result<(bool, Vec<super::messages::Pointer>), CoordinatorCallError> {
    let env = coordination.queue_env();
    let task = new.task.clone();
    let mut beside = Beside {
        placed: old.step == Some(StartStep::Pod) && new.step == Some(StartStep::Clone)
            || old.pod == PodAt::Resuming && new.pod == PodAt::Present,
        ..Beside::default()
    };
    let goes = old.pod == PodAt::Present && new.pod == PodAt::Suspending;
    if goes && new.state == WorkerState::Running {
        beside.at_rest = Some(new.unit.clone());
    }
    let mut unit = None;
    let mut end: Option<NoWorker> = None;
    match change {
        Some(Change::Released) => beside.pods = vec![PodWrite::Delete(new.unit.clone())],
        _ => {
            beside.pods = vec![PodWrite::put(old, new.clone())];
        }
    }
    match change {
        None | Some(Change::Released) => {}
        Some(Change::NoRoomToComeBack) => beside.quiet = true,
        Some(Change::PutAway) => {
            let put_away = super::worker_place::put_away(coordination, old, &new);
            beside.messages.push(put_away);
        }
        // The board tells of it with the mark that it sets.
        Some(Change::ComeBackFailed) => beside.failed = Some(new.unit.clone()),
        Some(Change::Started) => {
            let at = started.ok_or_else(|| super::queue::internal("a worker without a session"))?;
            let made = NewUnit::new(&new.project, &new.worktree, at.daemon.clone())
                .map_err(super::queue::internal)?
                .for_coordinator(CoordinatorId::new(new.coordinator.clone()))
                .with_session(at.session.clone());
            unit = Some(running_unit(&new, &at));
            beside.unit = Some((new.unit.clone(), made));
            beside.link = task.clone().map(|task| (task, new.unit.clone()));
            let body = json!({ "task": task, "ref": ref_of(coordination, &new) });
            beside.messages.push(event(
                &new.coordinator,
                None,
                Some(&new.unit),
                &start_key(&new.start_id),
                STARTED_EVENT,
                "a worker started",
                &body.to_string(),
            ));
        }
        Some(Change::NoWorker(kind)) => {
            end = Some(kind);
            let ended = |how| task.clone().map(|task| (task, how, new.cause.clone()));
            match kind {
                NoWorker::Failed => {
                    beside.ended_start = ended(LastStart::Failed);
                    let mut cause = cause_text(&new);
                    if let Some(failed) = super::worker_evidence::of_start(coordination, old) {
                        cause = format!("{cause}; its workspace {failed}");
                    }
                    let message = start_failed(coordination, &new, &cause);
                    beside.messages.push(message);
                }
                NoWorker::NoRoom { quiet } => {
                    beside.ended_start = ended(LastStart::NoRoom);
                    beside.quiet = quiet;
                    beside.messages.push(no_room(coordination, &new));
                }
                // Its coordinator is gone: nobody reads.
                NoWorker::Cancelled => {}
            }
        }
        Some(Change::Kept) => {
            let left: Value = new
                .unsaved
                .as_deref()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or(Value::Null);
            let body = json!({ "ref": ref_of(coordination, &new), "unsaved": left });
            beside.messages.push(of_worker(
                &new,
                &format!("{KEPT_EVENT}:{}", new.unit),
                KEPT_EVENT,
                "a closed worker is kept: it has unsaved work",
                &body,
            ));
        }
        Some(kind @ (Change::Unreachable | Change::Back { .. })) => {
            // Both name the same absence: a worker that goes away again is told again.
            let since = old.unlinked_since.unwrap_or(new.updated_at);
            let absence = format!("{UNREACHABLE_EVENT}:{}:{since}", new.unit);
            let away = match super::worker_evidence::of_absence(coordination, &new, since) {
                Some(failed) => {
                    format!("its workspace {failed} and does not answer; nothing in it is lost")
                }
                None => "its workspace does not answer; nothing in it is lost".to_owned(),
            };
            let why = new
                .cause_detail
                .as_deref()
                .filter(|_| new.cause.as_deref() == Some(WorkerCause::NotResumed.key()))
                .map(|why| format!(" ({why})"))
                .unwrap_or_default();
            let not_resumed = format!(
                "its session did not resume{why}: ask the user to start it again, or look at what \
                 was pushed and close its unit with close_unit"
            );
            let chosen = chosen_back(old, &new);
            let (key, event, subject, cause, next) = if kind == Change::Unreachable {
                (
                    absence,
                    UNREACHABLE_EVENT,
                    "a worker cannot be reached",
                    away.as_str(),
                    "wait: you are told when it is back, and its conversation goes on then. Do not \
                     start its work again; tell the user, who can discard it",
                )
            } else {
                (
                    format!("{absence}:back"),
                    BACK_EVENT,
                    "a worker is back",
                    match (&chosen, old.resize) {
                        (Some(words), _) => words.as_str(),
                        (None, Resize::Starting | Resize::WaitingForRoom) => {
                            "its workspace is up again, with the size it has now"
                        }
                        _ => "its workspace answers again",
                    },
                    if kind == (Change::Back { resumed: true }) {
                        "its conversation goes on where it was; you are told when its turn was cut off"
                    } else {
                        not_resumed.as_str()
                    },
                )
            };
            let body = json!({
                "task": task,
                "ref": ref_of(coordination, &new),
                "cause": cause,
                "next": next,
            });
            let message = of_worker(&new, &key, event, subject, &body);
            beside.messages.push(message);
        }
        Some(Change::WaitingForRoom) => {
            beside.messages.push(super::worker_resize::waits_for_room(
                coordination,
                old,
                &new,
            ));
        }
        Some(Change::Lost) => tell_lost(coordination, &mut beside, &new),
    }
    let now = env.now;
    let stored = change_beside(&env, &Projects::default(), None, &beside, unit, |board| {
        if let (Some(end), Some(task)) = (end, task.as_deref()) {
            end_start(board, task, end, now);
        }
    })?;
    let Some(((), mut pointers)) = stored else {
        return Ok((false, Vec::new()));
    };
    if change == Some(Change::Back { resumed: true }) {
        pointers.extend(unread_of(coordination, &new));
    }
    Ok((true, pointers))
}

/// What its coordinator reads of a worker that is back at the last size that a user chose (#3079
/// FR-015): the one that goes on at it, not one whose larger pod had room.
fn chosen_back(old: &WorkerRecord, new: &WorkerRecord) -> Option<String> {
    old.choosing()?;
    let choice = new.last_size.as_ref()?.choice.as_ref()?;
    (choice.stage == Stage::Back).then(|| {
        format!(
            "its workspace is up again at its last size ({} memory, {} CPU), which a user chose; \
             the value in force ({} memory, {} CPU) waits for its next workspace",
            choice.size.memory(),
            choice.size.cpu_limit(),
            choice.in_force.memory(),
            choice.in_force.cpu_limit()
        )
    })
}

/// What the live session of `row` has to be told once it is back: a pointer that was stored while it
/// was away is dropped after a while (FR-034). The board tells a parked one when it resumes it.
fn unread_of(
    coordination: &CoordinationService,
    row: &WorkerRecord,
) -> Option<super::messages::Pointer> {
    let units = coordination.units.units().ok()?;
    let live = |u: &&StoredUnit| u.record.id.as_str() == row.unit && !u.is_parked();
    let session = units.iter().find(live)?.session_id.as_deref()?;
    let env = coordination.queue_env();
    match super::messages::unread_pointer(&env.message_env(), &row.coordinator, session) {
        Ok(pointer) => pointer,
        Err(error) => {
            tracing::warn!(unit = row.unit, "worker pod: not told: {}", error.message);
            None
        }
    }
}

/// The item of `task`, whose start ended without a worker.
fn end_start(board: &mut Loaded, task: &str, end: NoWorker, now: i64) {
    let started = board
        .task(task)
        .is_some_and(|t| t.is_open() && t.unit.is_none() && !t.place_in(Phase::Todo));
    if !started {
        return;
    }
    match end {
        NoWorker::Failed => board.enter(task, Phase::Todo, MoveCause::StartFailed, now),
        NoWorker::NoRoom { .. } => board.enter(task, Phase::Todo, MoveCause::NoRoom, now),
        NoWorker::Cancelled => {
            board.end(task, Ending::Cancelled, MoveCause::CoordinatorRemoved);
        }
    }
}

fn no_room(coordination: &CoordinationService, row: &WorkerRecord) -> NewMessage {
    let body = json!({
        "task": row.task,
        "ref": ref_of(coordination, row),
        "cause": cause_text(row),
        "next": if row.task.is_some() {
            "you are told when to try again"
        } else {
            "try again later"
        },
    });
    event(
        &row.coordinator,
        None,
        None,
        &start_key(&row.start_id),
        NO_ROOM_EVENT,
        "there is no room for a worker",
        &body.to_string(),
    )
}

/// The sessions of the `units` that are away in the rows read `before` the sessions were listed, or
/// in those read after them (FR-034): the list may show one down that came back in between.
pub(super) fn away_sessions<'a>(
    units: &'a [StoredUnit],
    before: &[WorkerRecord],
    after: &[WorkerRecord],
) -> BTreeSet<&'a str> {
    let rows = before.iter().chain(after);
    let away: BTreeSet<&str> = rows
        .filter(|row| row.is_away())
        .map(|row| row.unit.as_str())
        .collect();
    let units = units.iter().filter(|u| away.contains(u.record.id.as_str()));
    units.filter_map(|u| u.session_id.as_deref()).collect()
}

/// The unit that the transaction inserts, as the board reads it in the same transaction.
fn running_unit(row: &WorkerRecord, at: &StartedAs) -> StoredUnit {
    StoredUnit {
        record: UnitRecord {
            id: UnitId::new(row.unit.clone()),
            project: row.project.clone(),
            worktree: row.worktree.clone(),
            coordinator: CoordinatorId::new(row.coordinator.clone()),
            attempt: 1,
            state: UnitState::Running,
            pr: None,
        },
        daemon: at.daemon.clone(),
        session_id: Some(at.session.clone()),
        workspace: None,
        parking: Default::default(),
        person_since: None,
    }
}

/// The task of a start that did not get its place goes back into TODO, to be told again; `f` moves
/// it. **Blocking.**
pub(super) fn give_back(
    env: &QueueEnv<'_>,
    task: &str,
    f: impl FnOnce(&mut Loaded),
) -> Result<(), CoordinatorCallError> {
    let beside = Beside {
        untold: vec![task.to_owned()],
        ..Beside::default()
    };
    if let Some(((), pointers)) = change_beside(env, &Projects::default(), None, &beside, None, f)?
    {
        env.outbox.park(env.now, pointers);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use micold_core::coordination::worker_pod::Accepted;

    use super::*;

    fn cloned(clone: Option<CloneState>) -> Option<CloneSeen> {
        let project: Project = serde_json::from_value(json!({
            "id": "d1/p", "daemon_id": "d1", "name": "a", "path": "/a",
            "identity": "remote:github.com/acme/a", "clone": clone,
        }))
        .unwrap();
        clone_of(&project, "a")
    }

    /// Review A of M2, F2: a worker that came back between the two reads is not judged by the list of
    /// sessions, which was made while it was down.
    #[test]
    fn a_worker_that_was_away_before_or_after_the_sessions_were_listed_is_left_alone() {
        let row = |unit: &str, unlinked_since| {
            let start = Accepted {
                unit: unit.into(),
                coordinator: "c1".into(),
                project: "a".into(),
                branch: "b".into(),
                worktree: "w".into(),
                task: None,
                start_id: "s".into(),
                has_prompt: false,
                session: Default::default(),
            };
            WorkerRecord {
                state: WorkerState::Running,
                unlinked_since,
                ..WorkerRecord::accepted(start, 1)
            }
        };
        let units = ["u1", "u2", "u3"].map(|unit| {
            let at = StartedAs {
                daemon: "d".into(),
                session: format!("s-{unit}"),
            };
            running_unit(&row(unit, None), &at)
        });
        let before = [row("u1", Some(5)), row("u2", None), row("u3", None)];
        let after = [row("u1", None), row("u2", Some(6)), row("u3", None)];
        let away = away_sessions(&units, &before, &after);
        assert_eq!(away, BTreeSet::from(["s-u1", "s-u2"]));
    }

    /// T017: only a host that refuses the repository ends a start at once; whatever else a clone
    /// fails of may not happen again, and a daemon that says nothing of a clone has it.
    #[test]
    fn a_refused_clone_is_told_from_one_that_broke_off() {
        let failed = |reason| {
            let repo = "acme/a".to_owned();
            cloned(Some(CloneState::Failed { repo, reason })).unwrap()
        };
        assert!(matches!(
            failed(CloneReason::NotFoundOrNoAccess),
            CloneSeen::Refused(_)
        ));
        for reason in [
            CloneReason::Unreachable,
            CloneReason::DiskFull,
            CloneReason::Interrupted,
            CloneReason::Other,
        ] {
            assert!(
                matches!(failed(reason), CloneSeen::BrokenOff(_)),
                "{reason:?}"
            );
        }
        let repo = "acme/a".to_owned();
        let under_way = cloned(Some(CloneState::Cloning { repo }));
        assert_eq!(under_way, Some(CloneSeen::UnderWay));
        assert_eq!(cloned(None), None);
    }

    #[test]
    fn what_a_coordinator_reads_names_no_daemon_and_no_pod() {
        let said = format!("daemon prov-1 of {} failed", instance_name("prov-1"));
        let clean = scrubbed(&said, "prov-1", "worker");
        assert_eq!(
            clean,
            "daemon the worker's daemon of the worker's pod failed"
        );
    }
}
