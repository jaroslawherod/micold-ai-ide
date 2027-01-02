//! The host room behind the board (#2956 research R5): what the last look saw of the daemons and the
//! cluster ([`Look`]), and the [`Rooms`] a board transaction makes of it with the rows it reads itself.
//! The room of a machine is in no table, so only the transaction of the capacity watch's tick, with a
//! look made just before it, gives it; every other one reads the last look to judge what is kept.

use super::capacity_offers_store::SqlOfferStore;
use crate::platform::store::Reading;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use micold_core::coordination::board::{wants_session, Item, Judged, Phase};
use micold_core::coordination::board::{HostNeed, Outside, Pool, PoolRoom, Rooms};
use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::coordination::placement::{choose_daemon, room};
use micold_core::coordination::places::Book;
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{WorkerRecord, WorkerState};
use micold_core::fleet::facts::DaemonFacts;

use super::board_sessions::STOP_SECS;
use super::board_store::Reads;
use super::coordinator_runtime_store::{runtime_rows_in, RuntimeRow};
use super::placing::{candidates_for, fresh_facts, online_daemons, placed_of};
use super::queue::had_earlier;
use super::queue_store::{SqlQueueStore, StoredTask};
use super::reservations_store::SqlReservationStore;
use super::worker_pods_store::{book_from, rows_in, Cluster};
use crate::coordination::service::CoordinationService;
use crate::platform::runtime::Shared;
use crate::workspaces::projects_store::ProjectRow;

/// A daemon that answers, as the last look saw it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Machine {
    /// What it reported last; none when that is old, which reads as room, as at a start.
    pub facts: Option<DaemonFacts>,
    /// The starts that hold a reservation on it.
    pub held: u32,
}

/// What the capacity watch saw.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    /// The daemons that answer.
    pub machines: BTreeMap<String, Machine>,
    /// Which of them could take work on each project, room aside.
    pub takes: BTreeMap<String, BTreeSet<String>>,
    /// Every worker that starts gets a pod of its own.
    pub own_pods: bool,
    /// The places for pods and what the cluster has; none when it was not read.
    pub cluster: Option<Cluster>,
}

impl Look {
    /// The room of the daemons as `shared` knows them now. What cannot be read is left out, so nothing
    /// is given on it. **Blocking.**
    pub(crate) fn at(
        shared: &Shared,
        coordination: &CoordinationService,
        own_pods: bool,
        cluster: Option<Cluster>,
    ) -> Self {
        let facts = fresh_facts(shared);
        let reservations = SqlReservationStore::new(
            Arc::clone(&coordination.reservations_db),
            Default::default(),
        );
        let machine = |daemon: String| {
            let held = reservations.held(&daemon, coordination.now()).ok()?;
            let facts = facts.get(&daemon).cloned();
            Some((daemon, Machine { facts, held }))
        };
        let machines = online_daemons(shared)
            .into_iter()
            .filter_map(machine)
            .collect();
        let rows = coordination.projects().rows.list().unwrap_or_default();
        let takes = |row: &ProjectRow| {
            let candidates = candidates_for(shared, &rows, &row.identity);
            let order = choose_daemon(&candidates, &placed_of(row)).unwrap_or_default();
            (row.identity.clone(), order.into_iter().collect())
        };
        Self {
            machines,
            takes: rows.iter().map(takes).collect(),
            own_pods,
            cluster,
        }
    }
}

/// What a transaction read of the pods.
struct Pods {
    rows: Vec<WorkerRecord>,
    coordinators: Vec<RuntimeRow>,
    book: Book,
}

/// The session of `unit` runs, or is about to: a parked worker has no process until its resume is
/// claimed (#2814 FR-031).
fn has_process(unit: &StoredUnit) -> bool {
    unit.record.state == UnitState::Running
        && (!unit.is_parked() || unit.parking.resume_started_at.is_some())
}

impl SqlQueueStore {
    /// Whether a host that could take work on `project` had room at the last look, beside the running
    /// `units`; none when no look tells (#2937).
    pub(super) fn host_room_for(&self, project: &str, units: &[StoredUnit]) -> Option<bool> {
        let look = self
            .look
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
        if look.own_pods {
            return None;
        }
        Some(look.takes.get(project)?.iter().any(|daemon| {
            look.machines.get(daemon).is_some_and(|m| {
                let here = units.iter().filter(|u| u.daemon == *daemon);
                let recorded = here.filter(|u| has_process(u)).count() as u64;
                room(m.facts.as_ref(), recorded, m.held).headroom
            })
        }))
    }

    /// Keeps since when the daemons of the registry are waited for (#3230 research R10): the start
    /// of this process while one of them has not been online since then, `None` once each has.
    pub fn waits_for_daemons(&self, since: Option<i64>) {
        *self.waiting.write().unwrap_or_else(|e| e.into_inner()) = since;
    }

    /// Whether a host that is not there may only be late: a daemon has not linked yet, and the
    /// time for it to do so is not over.
    pub(super) fn may_still_link(&self, now: i64) -> bool {
        let window = micold_core::fleet::resume::RESUME_WINDOW.as_secs() as i64;
        let since = *self.waiting.read().unwrap_or_else(|e| e.into_inner());
        since.is_some_and(|since| now < since + window)
    }

    /// The offers of room of this queue's tenant (#3230).
    pub(super) fn offers(&self) -> SqlOfferStore {
        SqlOfferStore::new(Arc::clone(&self.db), self.tenant.clone())
    }

    /// Keeps what the daemons were just seen to have.
    pub fn saw(&self, look: Look) {
        let mut last = self.look.write().unwrap_or_else(|e| e.into_inner());
        if last.as_ref().is_some_and(|old| old.cluster != look.cluster) {
            self.cluster_changes.fetch_add(1, Ordering::Relaxed);
        }
        *last = Some(Arc::new(look));
    }

    /// The answer of `ask` to a board that knows `cluster`; `None` before the first look. The last look
    /// has no cluster when no first task waited at it: one that was marked since then keeps its place
    /// from who read this. A look that began before `cluster` was read may end while `ask` reads the
    /// board, and bring back none or an older one, in which a place that is free now is still taken and
    /// so kept for nobody: then it is asked once more, also when a later look has `cluster` again by
    /// the end (#3193). One caller at a time, under the place lock.
    pub fn with_cluster<T>(&self, cluster: &Cluster, mut ask: impl FnMut() -> T) -> Option<T> {
        loop {
            let before = {
                let mut last = self.look.write().unwrap_or_else(|e| e.into_inner());
                let look = last.as_mut()?;
                let look = Arc::make_mut(look);
                look.cluster = Some(cluster.clone());
                // Only the pod service asks, and the first look is made before it is there (#3193).
                look.own_pods = true;
                self.cluster_changes.load(Ordering::Relaxed)
            };
            let answer = ask();
            // Under the lock, so that no look is between its count and its write.
            let _last = self.look.read().unwrap_or_else(|e| e.into_inner());
            if self.cluster_changes.load(Ordering::Relaxed) == before {
                return Some(answer);
            }
        }
    }

    /// The host room for a transaction that read `tasks`, over the last look, with the rows of the
    /// workers' pods; none before the first.
    pub(super) async fn rooms_in(
        &self,
        read: &mut Reading<'_>,
        tasks: &[StoredTask],
        items: &[Item],
        reads: Reads<'_>,
        now: i64,
        quiet_until: Option<i64>,
    ) -> Result<Option<(Rooms, Vec<WorkerRecord>)>, sqlx::Error> {
        let look = self.look.read().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(look) = look else {
            return Ok(None);
        };
        let tenant = self.tenant();
        let rows = rows_in(&mut *read, &tenant).await?;
        let coordinators = runtime_rows_in(&mut *read, &tenant).await?;
        let unread = Cluster::default();
        let cluster = look.cluster.as_ref().unwrap_or(&unread);
        let book = book_from(
            read.conn(),
            &self.db,
            &self.tenant,
            &rows,
            &coordinators,
            cluster,
        )
        .await?;
        let pods = Pods {
            rows,
            coordinators,
            book,
        };
        let world = Seen {
            look: &look,
            tasks,
            items,
            units: reads.units,
            pods: &pods,
            now,
        };
        let rooms = world.rooms(reads.fresh, quiet_until);
        Ok(Some((rooms, pods.rows)))
    }
}

/// What the [`Rooms`] are made of.
struct Seen<'a> {
    look: &'a Look,
    tasks: &'a [StoredTask],
    items: &'a [Item],
    units: &'a [StoredUnit],
    pods: &'a Pods,
    now: i64,
}

impl Seen<'_> {
    fn rooms(&self, fresh: bool, quiet_until: Option<i64>) -> Rooms {
        let mut rooms = Rooms {
            fresh,
            coordinator_waits: self.pods.book.hold(),
            quiet_until,
            running: self
                .pods
                .coordinators
                .iter()
                .filter(|r| r.state == PodState::Running)
                .map(|r| r.coordinator.clone())
                .collect(),
            ..Rooms::default()
        };
        for (daemon, machine) in &self.look.machines {
            let room = self.machine(daemon, machine);
            rooms.pools.insert(Pool::Machine(daemon.clone()), room);
        }
        if self.look.own_pods && self.look.cluster.is_some() {
            rooms.pools.insert(Pool::Pods, self.pods_pool());
        }
        for (task, item) in self.tasks.iter().zip(self.items) {
            if let Some(need) = self.need(task, item) {
                rooms.needs.insert(task.task.id.clone(), need);
            }
            let row = task.unit.as_deref().and_then(|id| self.pod(id));
            let id = || task.task.id.clone();
            let gone = |row: &&WorkerRecord| {
                row.over.is_none() && matches!(row.pod, PodAt::Suspending | PodAt::Away)
            };
            if let Some(row) = row.filter(|row| task.is_open() && gone(row)) {
                rooms.gone.insert(id());
                if row.gave_up() {
                    rooms.gave_up.insert(id());
                }
            }
        }
        rooms
    }

    fn unit(&self, task: &StoredTask) -> Option<&StoredUnit> {
        let id = task.unit.as_deref()?;
        self.units.iter().find(|u| u.record.id.as_str() == id)
    }

    fn pod(&self, unit: &str) -> Option<&WorkerRecord> {
        self.pods.rows.iter().find(|row| row.unit == unit)
    }

    /// Whether the look at the sessions stops the session of the closed `unit` and parks it then: it was
    /// the worker of a task that ended, or of an earlier start of one. Nothing stops any other one.
    fn is_over(&self, unit: &StoredUnit) -> bool {
        let record = &unit.record;
        let was_of = |t: &StoredTask| {
            !t.is_open() && t.unit.as_deref() == Some(record.id.as_str()) || had_earlier(t, unit)
        };
        record.state == UnitState::Done && self.tasks.iter().any(was_of)
    }

    /// What `task` needs once its worker has something to do; none when it was not looked at.
    fn need(&self, task: &StoredTask, item: &Item) -> Option<HostNeed> {
        if !task.is_open() {
            return None;
        }
        let Some(id) = task.unit.as_deref() else {
            if self.look.own_pods {
                // One that starts has its place (#2968).
                let starts = |row: &&WorkerRecord| {
                    row.state == WorkerState::Starting && row.task.as_ref() == Some(&task.task.id)
                };
                if !task.place_in(Phase::Todo) && self.pods.rows.iter().any(|row| starts(&row)) {
                    return Some(HostNeed::Has);
                }
                self.look.cluster.as_ref()?;
                return Some(HostNeed::OneOf([Pool::Pods].into()));
            }
            let takes = self.look.takes.get(&task.task.project)?;
            let pools: BTreeSet<Pool> = takes
                .iter()
                .filter(|d| self.look.machines.contains_key(*d))
                .map(|d| Pool::Machine(d.clone()))
                .collect();
            return Some(if pools.is_empty() {
                HostNeed::Unreachable
            } else {
                HostNeed::OneOf(pools)
            });
        };
        if let Some(row) = self.pod(id).filter(|row| row.over.is_none()) {
            // The place of one that a user wants back is taken by its driver (#2968).
            let by_driver = row.by_hand && row.wanted_since.is_some();
            return Some(match row.pod {
                PodAt::Present | PodAt::Resuming => HostNeed::Has,
                PodAt::Away if !by_driver => HostNeed::OneOf([Pool::Pods].into()),
                PodAt::Suspending | PodAt::Away => HostNeed::Unreachable,
            });
        }
        // Its unit is written a moment after its start.
        let unit = self.unit(task)?;
        if !self.look.machines.contains_key(&unit.daemon) {
            return Some(HostNeed::Unreachable);
        }
        if has_process(unit) || on_its_way(task, item, unit) {
            return Some(HostNeed::Has);
        }
        let own = Pool::Machine(unit.daemon.clone());
        Some(HostNeed::OneOf([own].into()))
    }

    fn machine(&self, daemon: &str, machine: &Machine) -> PoolRoom {
        let mut room = PoolRoom::default();
        let mut recorded = 0;
        let here = |u: &&StoredUnit| u.daemon == daemon && self.pod(u.record.id.as_str()).is_none();
        for unit in self.units.iter().filter(here) {
            let id = unit.record.id.as_str();
            let mut theirs = self.tasks.iter().zip(self.items);
            let of = theirs.find(|(t, _)| t.unit.as_deref() == Some(id));
            let open = of.filter(|(t, _)| t.is_open());
            let runs = has_process(unit);
            recorded += u64::from(runs || open.is_some_and(|(t, i)| on_its_way(t, i, unit)));
            // A session that is not wanted any more: its place comes back once it ended.
            let stopped = |at: i64| self.now - at < STOP_SECS;
            let held = open.is_some_and(|(t, _)| t.on_hold());
            let over = unit.session_id.is_some() && self.is_over(unit);
            let going = if unit.is_parked() {
                !runs && unit.parking.at.is_some_and(stopped)
            } else {
                over || held && runs
            };
            room.leaving += u32::from(going);
            match open {
                Some((task, item)) if runs || on_its_way(task, item, unit) => {
                    room.holders.insert(task.task.id.clone());
                }
                None if runs => {
                    room.outside.insert(Outside::OtherWorkers);
                }
                _ => {}
            }
        }
        let facts = machine.facts.as_ref();
        let places = micold_core::coordination::placement::room(facts, recorded, machine.held);
        room.free = places.places;
        if let Some(facts) = facts {
            if facts.live_workers > recorded + u64::from(room.leaving) {
                room.outside.insert(Outside::UserSessions);
            }
            if facts.live_coordinators > 0 {
                room.outside.insert(Outside::Coordinators);
            }
        }
        room
    }

    fn pods_pool(&self) -> PoolRoom {
        let book = &self.pods.book;
        let mut room = PoolRoom {
            free: book.limit.saturating_sub(book.taken()),
            reserved: book.reserved(),
            ..PoolRoom::default()
        };
        // One without a pod takes no place, whatever its state (#2968).
        let with_place = self.pods.rows.iter().filter(|r| r.pod != PodAt::Away);
        for row in with_place {
            let task = row.task.as_deref();
            let of = task.and_then(|id| self.tasks.iter().find(|t| t.task.id == id));
            let held = of.is_some_and(StoredTask::on_hold);
            match (row.state, task) {
                (WorkerState::Checking | WorkerState::Releasing, _) => room.leaving += 1,
                _ if row.pod == PodAt::Suspending => room.leaving += 1,
                // Its pod goes at once, unless a user works in it.
                (WorkerState::Kept, _) if !row.by_hand => room.leaving += 1,
                (WorkerState::Kept, _) => {
                    room.outside.insert(Outside::KeptPods);
                }
                // One that cannot be reached keeps its pod, as one that runs (#2915 FR-034).
                (WorkerState::Starting | WorkerState::Running | WorkerState::Unreachable, None) => {
                    room.outside.insert(Outside::OtherWorkers);
                }
                // A hold ends the start (#2956 FR-031), and gives the pod of one that ran back (#2968).
                (_, Some(_)) if held => room.leaving += 1,
                (_, Some(task)) => {
                    room.holders.insert(task.to_owned());
                }
            }
        }
        let own = |row: &&RuntimeRow| {
            row.placement == Placement::Dedicated
                && !matches!(row.state, PodState::Removing | PodState::Removed)
        };
        if self.pods.coordinators.iter().any(|row| own(&row)) {
            room.outside.insert(Outside::Coordinators);
        }
        room
    }
}

/// Whether the worker of `task` was given its place and no look at the sessions brought it back yet.
/// One that found its machine full asks for room again.
fn on_its_way(task: &StoredTask, item: &Item, unit: &StoredUnit) -> bool {
    unit.record.state == UnitState::Running
        && unit.is_parked()
        && !task.machine_wait
        && wants_session(item, Judged::default())
}
