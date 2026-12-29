//! Who gets the room (#2956, data-model.md *Asks* and *Keeping room*): the asks of the items that
//! wait, in one order for slots and host room, and the room that a first task keeps from others.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use super::{
    apply_to, held_by, paused, ready, start_barred, wants_session, Board, Checks, Item, Limits,
    MoveCause, Open, Phase, Slot, StartRefusal, StartState, WaitCause,
};

/// Where host room is counted.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pool {
    /// The sessions one machine admits.
    Machine(String),
    /// The pods for workers that the installation allows.
    Pods,
}

/// What has host room and is not on the board (FR-018).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Outside {
    /// Sessions a user started.
    UserSessions,
    /// Coordinators.
    Coordinators,
    /// Workers without a queued task.
    OtherWorkers,
    /// Pods in which a user saves the unsaved work of closed units.
    KeptPods,
    /// What a held or ended task still has on a machine that cannot be reached.
    Unreachable,
}

/// The places of one [`Pool`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PoolRoom {
    /// How many are free.
    pub free: u32,
    /// The tasks that have one.
    pub holders: BTreeSet<String>,
    /// How many are being given back.
    pub leaving: u32,
    /// What else has one.
    pub outside: BTreeSet<Outside>,
    /// How many of the free ones are kept for workers whose session a user started (#2968): every
    /// ask but a first task's leaves them.
    pub reserved: u32,
}

/// What an item needs of host room when its worker has something to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostNeed {
    /// Nothing: it has its place.
    Has,
    /// A place in one of these.
    OneOf(BTreeSet<Pool>),
    /// Its machine cannot be reached.
    Unreachable,
}

/// The host room as the last look saw it (research R5).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rooms {
    /// It was made for this very transaction: only then host room is given.
    pub fresh: bool,
    /// The places.
    pub pools: BTreeMap<Pool, PoolRoom>,
    /// What each unended item needs; one that is not here was not looked at yet.
    pub needs: BTreeMap<String, HostNeed>,
    /// A coordinator waits for a pod: none is made for a worker (#2915 FR-015).
    pub coordinator_waits: bool,
    /// Until when no pod is tried after the cluster had no space, Unix seconds.
    pub quiet_until: Option<i64>,
    /// The coordinators that run.
    pub running: BTreeSet<String>,
    /// The tasks whose worker gave its pod back, or is giving it back (#2968).
    pub gone: BTreeSet<String>,
    /// Those of them whose come-back failed for good: they ask for nothing.
    pub gave_up: BTreeSet<String>,
    /// The tasks whose worker's pod was given a place in this run.
    pub brought: BTreeSet<String>,
}

impl Rooms {
    /// Whether a pod can be made now, if there is a place.
    fn pods_open(&self) -> bool {
        self.quiet_until.is_none() && !self.coordinator_waits
    }

    fn free(&self, pool: &Pool) -> u32 {
        if *pool == Pool::Pods && !self.pods_open() {
            return 0;
        }
        self.pools.get(pool).map_or(0, |p| p.free)
    }

    /// The free places of `pool` for a first task, or for any other.
    fn free_for(&self, pool: &Pool, first: bool) -> u32 {
        let kept = self.pools.get(pool).filter(|_| !first);
        self.free(pool)
            .saturating_sub(kept.map_or(0, |p| p.reserved))
    }

    /// Takes a place for `task` in the pool of `of` with the most free ones.
    pub(super) fn give(&mut self, task: &str, of: &BTreeSet<Pool>) {
        let most = of.iter().max_by_key(|p| self.free(p)).cloned();
        if let Some(room) = most.and_then(|p| self.pools.get_mut(&p)) {
            room.free = room.free.saturating_sub(1);
            room.holders.insert(task.to_owned());
        }
        self.needs.insert(task.to_owned(), HostNeed::Has);
        if self.gone.remove(task) {
            self.brought.insert(task.to_owned());
        }
    }
}

/// A kind of room.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A slot.
    Phase {
        /// The project.
        project: String,
        /// The phase.
        phase: Phase,
    },
    /// A place in PLAN and IMPLEMENT over all projects.
    AllProjects,
    /// A place in one of these pools; with none, host room that was not looked at yet.
    Host(BTreeSet<Pool>),
}

impl Kind {
    /// Whether a place of `other` can be one of this kind.
    fn touches(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Host(a), Self::Host(b)) => !a.is_disjoint(b),
            _ => self == other,
        }
    }

    fn unknown(&self) -> bool {
        matches!(self, Self::Host(pools) if pools.is_empty())
    }
}

/// The room an item needs to go on, and what of it is counted once it has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Need {
    pub(super) kinds: Vec<Kind>,
    takes: Vec<Kind>,
    /// A return: the bound of the phase counts, not its limit (#2814 FR-014).
    returning: bool,
    /// It is a first task's: no place is kept from it for a worker that comes back (#2968).
    first: bool,
}

/// How an ask is carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// The item gets a slot in its phase.
    Slot,
    /// It makes its pending move.
    Move,
    /// It has its slot, and the pod of its worker gets a place (#2968).
    Pod,
    /// By others, after the board: the start of a first task, the session of a return.
    Elsewhere,
}

/// The classes of FR-013, in order. Of two first tasks the one with the higher order goes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    First(std::cmp::Reverse<u64>),
    Return,
    WithoutSlot,
    Forward,
}

/// One item that waits for room.
#[derive(Debug, Clone)]
pub(super) struct Ask {
    pub(super) at: usize,
    class: Class,
    pub(super) need: Need,
    pub(super) step: Step,
    group: (String, Phase),
    since: i64,
}

/// The phase and the project-wide place that an item in `to` takes.
fn places(board: &Board, item: &Item, to: Phase) -> Vec<Kind> {
    let mut kinds = Vec::new();
    if board.limit(&item.project, to).is_some() {
        kinds.push(Kind::Phase {
            project: item.project.clone(),
            phase: to,
        });
    }
    if active(to) {
        kinds.push(Kind::AllProjects);
    }
    kinds
}

fn active(phase: Phase) -> bool {
    matches!(phase, Phase::Plan | Phase::Implement)
}

/// The host room `item` needs; none when it has it.
fn host(board: &Board, item: &Item) -> Option<Kind> {
    match board.rooms.as_ref().and_then(|r| r.needs.get(&item.id)) {
        Some(HostNeed::Has) => None,
        Some(HostNeed::OneOf(pools)) => Some(Kind::Host(pools.clone())),
        Some(HostNeed::Unreachable) | None => Some(Kind::Host(BTreeSet::new())),
    }
}

/// Whether the pod of the worker of `item` was given back.
fn is_gone(board: &Board, item: &Item) -> bool {
    let rooms = board.rooms.as_ref();
    rooms.is_some_and(|r| r.gone.contains(&item.id))
}

/// Whether the last look left host room for a start of `item`: a start that is tried without it only fails.
/// One that was not looked at yet may be tried.
pub fn host_room(board: &Board, item: &Item) -> bool {
    let need = |r: &Rooms| match r.needs.get(&item.id) {
        Some(HostNeed::OneOf(pools)) => {
            let first = item.first.is_some();
            pools.iter().any(|p| r.free_for(p, first) > 0)
        }
        Some(HostNeed::Unreachable) => false,
        Some(HostNeed::Has) | None => true,
    };
    board.rooms.as_ref().is_none_or(need)
}

/// What `item` needs to start in `target`.
fn start_need(board: &Board, item: &Item, target: Phase) -> Need {
    let mut kinds = places(board, item, target);
    kinds.extend(host(board, item));
    Need {
        takes: kinds.clone(),
        kinds,
        returning: false,
        first: item.first.is_some(),
    }
}

/// What `item` needs for its pending move or, without one, to go on where it is; read as after a
/// resume while it is on hold. None when it lacks nothing.
fn need(board: &Board, item: &Item) -> Option<(Need, Step)> {
    let open = item.open()?;
    let resumed = matches!(open.slot, Slot::AfterHold { .. } | Slot::OnHold);
    if open.phase == Phase::Todo {
        let target = super::super::queue::start_phase(item.fast_path);
        return Some((start_need(board, item, target), Step::Elsewhere));
    }
    let returning = open.want.is_some_and(|w| w.cause.is_return());
    if open.slot == Slot::Paused && !returning {
        let mut kinds = places(board, item, open.phase);
        kinds.retain(|k| *k != Kind::AllProjects);
        if is_gone(board, item) && works_after(board, item) {
            kinds.extend(host(board, item));
        }
        let takes = kinds.clone();
        let need = Need {
            kinds,
            takes,
            returning,
            first: item.first.is_some(),
        };
        return Some((need, Step::Slot));
    }
    if open.want.is_none() && !resumed && is_gone(board, item) {
        let kinds = host(board, item).filter(|_| wants_session(item, item.judged))?;
        let need = Need {
            takes: vec![kinds.clone()],
            kinds: vec![kinds],
            returning: true,
            first: item.first.is_some(),
        };
        return Some((need, Step::Pod));
    }
    if open.want.is_none() && !resumed {
        if !item.machine_wait || !wants_session(item, item.judged) {
            return None;
        }
        let kinds: Vec<Kind> = host(board, item)
            .filter(|k| !k.unknown())
            .into_iter()
            .collect();
        if kinds.is_empty() {
            return None;
        }
        let need = Need {
            takes: kinds.clone(),
            kinds,
            returning: true,
            first: item.first.is_some(),
        };
        return Some((need, Step::Elsewhere));
    }
    let to = open.want.map_or(open.phase, |w| w.to);
    let mut takes = places(board, item, to);
    if open.holds_slot() && active(open.phase) {
        // It is counted there already.
        takes.retain(|k| *k != Kind::AllProjects);
    }
    let mut kinds = takes.clone();
    if returning || !resumed {
        kinds.retain(|k| *k != Kind::AllProjects);
    }
    if (resumed || is_gone(board, item)) && works_after(board, item) {
        let host = host(board, item);
        kinds.extend(host.clone());
        takes.extend(host);
    }
    let step = if open.want.is_some() {
        Step::Move
    } else {
        Step::Slot
    };
    let need = Need {
        kinds,
        takes,
        returning,
        first: item.first.is_some(),
    };
    Some((need, step))
}

/// Whether the worker of `item` has something to do once the item has the room it asks for.
fn works_after(board: &Board, item: &Item) -> bool {
    let mut then = item.clone();
    if let Some(open) = then.open_mut() {
        open.slot = Slot::Taken;
    }
    let built_in = Limits::default();
    let limits = board.limits.get(&item.project).unwrap_or(&built_in);
    apply_to(&mut then, limits, 0);
    wants_session(&then, then.judged)
}

/// The asks of `item`: none when it does not wait for room.
fn asks_of(board: &Board, at: usize, item: &Item, open: &Open) -> Vec<Ask> {
    let returning = open.want.filter(|w| w.cause.is_return());
    let to_todo = returning.is_some_and(|w| w.cause == MoveCause::RejectedToTodo);
    let rests = match open.slot {
        Slot::OnHold | Slot::Released => true,
        Slot::AfterHold { .. } => !open.blocks.is_empty(),
        Slot::Taken | Slot::Paused => false,
    };
    if rests && !to_todo {
        return Vec::new();
    }
    let mut asks = Vec::new();
    let mut add = |class: Class, (need, step): (Need, Step), phase: Phase, since: i64| {
        asks.push(Ask {
            at,
            class: item
                .first
                .map_or(class, |f| Class::First(std::cmp::Reverse(f.order))),
            need,
            step,
            group: (item.project.clone(), phase),
            since,
        });
    };
    if let Some(want) = returning {
        if let Some(need) = need(board, item) {
            add(Class::Return, need, want.to, want.since);
        }
    }
    match open.slot {
        Slot::Paused if ready(board, item) => {
            let mut here = item.clone();
            if let Some(open) = here.open_mut() {
                open.want = None;
            }
            if let Some((mut need, step)) = need(board, &here) {
                if open.want.is_some() {
                    // Its work here is done, so its worker has nothing to do in this slot.
                    need.kinds.retain(|k| !matches!(k, Kind::Host(_)));
                    need.takes.clone_from(&need.kinds);
                }
                add(Class::WithoutSlot, (need, step), open.phase, open.since);
            }
            // While its phase is full it can still make its move.
            let onward = open
                .want
                .filter(|_| open.blocks.is_empty() && returning.is_none());
            if let Some(want) = onward {
                here.state = item.state.clone();
                if let Some(open) = here.open_mut() {
                    open.slot = Slot::Taken;
                }
                if let Some(need) = need(board, &here) {
                    add(Class::Forward, need, want.to, want.since);
                }
            }
        }
        _ if returning.is_some() => {}
        Slot::AfterHold { since } => {
            if let Some(need) = need(board, item) {
                add(Class::WithoutSlot, need, open.phase, since);
            }
        }
        Slot::Taken if open.phase == Phase::Todo => {
            if item.first.is_some() && standing_obstacle(board, item).is_none() {
                if let Some(need) = need(board, item) {
                    add(Class::Forward, need, Phase::Todo, open.since);
                }
            }
        }
        Slot::Taken => match open.want {
            Some(want) if open.blocks.is_empty() && !paused(board, item) => {
                if let Some(need) = need(board, item) {
                    add(Class::Forward, need, want.to, want.since);
                }
            }
            Some(_) => {}
            None => {
                if let Some(need) = need(board, item) {
                    add(Class::Return, need, open.phase, open.since);
                }
            }
        },
        Slot::Paused | Slot::OnHold | Slot::Released => {}
    }
    asks
}

/// Orders one group of returns or forward moves as #2814 FR-008 does: the best queue position of
/// each coordinator, the longest waiting of these first, and so on.
fn in_queue_order(board: &Board, group: Vec<Ask>) -> Vec<Ask> {
    let mut queues: BTreeMap<&str, Vec<Ask>> = BTreeMap::new();
    for ask in group {
        let coordinator = board.items[ask.at].coordinator.as_str();
        queues.entry(coordinator).or_default().push(ask);
    }
    let position = |ask: &Ask| board.items[ask.at].position;
    let mut queues: Vec<VecDeque<Ask>> = queues
        .into_values()
        .map(|mut asks| {
            asks.sort_by_key(position);
            asks.into()
        })
        .collect();
    let mut ordered = Vec::new();
    while let Some(ask) = queues
        .iter_mut()
        .filter(|q| !q.is_empty())
        .min_by_key(|q| q.front().map(|a| (a.since, position(a))))
        .and_then(VecDeque::pop_front)
    {
        ordered.push(ask);
    }
    ordered
}

/// Every ask of `board`, in the order of FR-013.
pub(super) fn asks(board: &Board) -> Vec<Ask> {
    let mut classes: BTreeMap<Class, Vec<Ask>> = BTreeMap::new();
    for (at, item) in board.items.iter().enumerate() {
        if let Some(open) = item.open() {
            for ask in asks_of(board, at, item, open) {
                classes.entry(ask.class).or_default().push(ask);
            }
        }
    }
    let mut ordered = Vec::new();
    for (class, mut asks) in classes {
        match class {
            Class::First(_) => ordered.append(&mut asks),
            Class::WithoutSlot => {
                asks.sort_by_key(|a| (a.since, board.items[a.at].position));
                ordered.append(&mut asks);
            }
            Class::Return | Class::Forward => {
                let mut groups: BTreeMap<(String, Phase), Vec<Ask>> = BTreeMap::new();
                for ask in asks {
                    groups.entry(ask.group.clone()).or_default().push(ask);
                }
                for group in groups.into_values() {
                    ordered.extend(in_queue_order(board, group));
                }
            }
        }
    }
    ordered
}

/// The items of `project` that wait for IMPLEMENT, in the order in which places there are given
/// (#2903 FR-001). An item that also asks for a slot where it is stands where its move does.
pub(super) fn implement_line<'a>(board: &'a Board, project: &str) -> Vec<&'a str> {
    let waits = |item: &Item| {
        let cause = held_by(board, item, Checks::NotReported);
        matches!(cause, Some(WaitCause::Phase { phase, .. }) if phase == Phase::Implement)
    };
    let step = |item: &Item| match item.open().and_then(|o| o.want) {
        Some(_) => Step::Move,
        None => Step::Slot,
    };
    asks(board)
        .into_iter()
        .map(|ask| (&board.items[ask.at], ask.step))
        .filter(|(item, by)| item.project == project && *by == step(item) && waits(item))
        .map(|(item, _)| item.id.as_str())
        .collect()
}

/// The places as they are while the asks are gone through.
#[derive(Debug, Clone)]
struct Reckoning<'a> {
    board: &'a Board,
    held: BTreeMap<(&'a str, Phase), u32>,
    active: u32,
    /// The places taken in the reckoning only, per pool.
    taken: BTreeMap<Pool, u32>,
    /// What [`Self::holders`] found: the board does not change under a reckoning.
    found: Rc<RefCell<BTreeMap<Kind, Rc<BTreeSet<usize>>>>>,
}

impl<'a> Reckoning<'a> {
    fn of(board: &'a Board) -> Self {
        let mut held: BTreeMap<(&str, Phase), u32> = BTreeMap::new();
        for item in &board.items {
            if let Some(open) = item.open().filter(|o| o.holds_slot()) {
                *held.entry((&item.project, open.phase)).or_insert(0) += 1;
            }
        }
        let active = held
            .iter()
            .filter(|((_, phase), _)| active(*phase))
            .map(|(_, count)| count)
            .sum();
        Self {
            board,
            held,
            active,
            taken: BTreeMap::new(),
            found: Rc::default(),
        }
    }

    fn pool(&self, pool: &Pool, first: bool) -> u32 {
        let rooms = self.board.rooms.as_ref();
        let free = rooms.map_or(0, |r| r.free_for(pool, first));
        free.saturating_sub(self.taken.get(pool).copied().unwrap_or(0))
    }

    /// The count and the most of `kind`, for a return its bound.
    fn count(&self, kind: &Kind, returning: bool) -> Option<(u32, u32)> {
        match kind {
            Kind::Phase { project, phase } => {
                let built_in = Limits::default();
                let limits = self.board.limits.get(project).unwrap_or(&built_in);
                let most = if returning {
                    limits.bound(*phase)
                } else {
                    limits.of(*phase)
                };
                let held = self.held.get(&(project.as_str(), *phase)).copied();
                most.map(|most| (held.unwrap_or(0), most))
            }
            Kind::AllProjects => Some((self.active, self.board.global_cap)),
            Kind::Host(_) => None,
        }
    }

    /// The free places of `kind`.
    fn free(&self, kind: &Kind, need: &Need) -> u32 {
        if let Kind::Host(pools) = kind {
            return pools.iter().fold(0, |sum: u32, pool| {
                sum.saturating_add(self.pool(pool, need.first))
            });
        }
        self.count(kind, need.returning)
            .map_or(u32::MAX, |(held, most)| most.saturating_sub(held))
    }

    fn fits(&self, need: &Need) -> bool {
        let fresh = self.board.rooms.as_ref().is_some_and(|r| r.fresh);
        need.kinds
            .iter()
            .all(|kind| (fresh || !matches!(kind, Kind::Host(_))) && self.free(kind, need) > 0)
    }

    fn take(&mut self, kinds: &[Kind]) {
        for kind in kinds {
            match kind {
                Kind::Phase { project, phase } => {
                    let key = self
                        .board
                        .items
                        .iter()
                        .find(|i| i.project == *project)
                        .map(|i| (i.project.as_str(), *phase));
                    if let Some(key) = key {
                        *self.held.entry(key).or_insert(0) += 1;
                    }
                }
                Kind::AllProjects => self.active += 1,
                Kind::Host(pools) => {
                    if let Some(pool) = pools.iter().max_by_key(|p| self.pool(p, true)) {
                        *self.taken.entry(pool.clone()).or_insert(0) += 1;
                    }
                }
            }
        }
    }

    /// The items that have a place of `kind`, without those that wait in the reckoning only.
    fn holders(&self, kind: &Kind) -> Rc<BTreeSet<usize>> {
        if let Some(found) = self.found.borrow().get(kind) {
            return found.clone();
        }
        let items = self.board.items.iter().enumerate();
        let holders: BTreeSet<usize> = items
            .filter(|(_, item)| {
                let Some(open) = item.open() else {
                    return false;
                };
                match kind {
                    Kind::Phase { project, phase } => {
                        open.holds_slot() && item.project == *project && open.phase == *phase
                    }
                    Kind::AllProjects => open.holds_slot() && active(open.phase),
                    Kind::Host(pools) => pools.iter().any(|p| {
                        let room = self.board.rooms.as_ref().and_then(|r| r.pools.get(p));
                        room.is_some_and(|r| r.holders.contains(&item.id))
                    }),
                }
            })
            .map(|(at, _)| at)
            .collect();
        let holders = Rc::new(holders);
        let mut found = self.found.borrow_mut();
        found.insert(kind.clone(), holders.clone());
        holders
    }

    fn leaving(&self, kind: &Kind) -> bool {
        let Kind::Host(pools) = kind else {
            return false;
        };
        let rooms = self.board.rooms.as_ref();
        pools
            .iter()
            .filter_map(|p| rooms.and_then(|r| r.pools.get(p)))
            .any(|r| r.leaving > 0)
    }

    fn outside(&self, kind: &Kind) -> BTreeSet<Outside> {
        let Kind::Host(pools) = kind else {
            return BTreeSet::new();
        };
        let rooms = self.board.rooms.as_ref();
        pools
            .iter()
            .filter_map(|p| rooms.and_then(|r| r.pools.get(p)))
            .flat_map(|r| r.outside.iter().copied())
            .collect()
    }
}

/// Why a first task keeps no room (FR-018).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obstacle {
    /// The item it comes after is not far enough.
    Dependency,
    /// It is BLOCKED.
    Blocked,
    /// Its coordinator does not run, and only the runtime starts it.
    CoordinatorStopped,
    /// Its last start failed.
    StartFailed,
    /// The cluster had no space for a pod.
    NoSpace {
        /// When it is tried again, Unix seconds.
        next_try: i64,
    },
    /// A waiting coordinator gets the next pod.
    CoordinatorFirst,
    /// Its machine cannot be reached.
    Unreachable,
    /// Nothing on the board has the room it lacks.
    Outside(Vec<Outside>),
}

/// The obstacle of the first task `item` that does not depend on who has the room it lacks.
fn standing_obstacle(board: &Board, item: &Item) -> Option<Obstacle> {
    let open = item.open()?;
    let rooms = board.rooms.as_ref();
    let need_of = rooms.and_then(|r| r.needs.get(&item.id));
    let unreachable = need_of == Some(&HostNeed::Unreachable);
    if open.phase != Phase::Todo {
        if !open.blocks.is_empty() {
            return Some(Obstacle::Blocked);
        }
        let returning = open.want.is_some_and(|w| w.cause.is_return());
        if !returning && (paused(board, item) || open.slot == Slot::Paused && !ready(board, item)) {
            return Some(Obstacle::Dependency);
        }
        // A pod that is being given back comes back after that: nothing is out of reach (#2968).
        let asks_host = matches!(open.slot, Slot::AfterHold { .. })
            && works_after(board, item)
            && !is_gone(board, item);
        return (unreachable && asks_host).then_some(Obstacle::Unreachable);
    }
    let selection = std::slice::from_ref(&item.project);
    // No wildcard: a refusal that is added has to say here whether it is about room.
    match start_barred(board, &item.coordinator, &item.id, selection) {
        Some(StartRefusal::TaskWaiting { .. }) => return Some(Obstacle::Dependency),
        Some(StartRefusal::TaskBlocked | StartRefusal::ProjectNotAssigned { .. }) => {
            return Some(Obstacle::Blocked)
        }
        // Not a first task in TODO.
        Some(
            StartRefusal::OnHold
            | StartRefusal::UnknownTask
            | StartRefusal::TaskRunning
            | StartRefusal::TaskFinished,
        ) => return None,
        // Room.
        Some(StartRefusal::NoCapacity { .. } | StartRefusal::KeptForFirst { .. }) | None => {}
    }
    match item.start {
        StartState::Ready => {}
        StartState::Failed => return Some(Obstacle::StartFailed),
        StartState::NoSpace { next_try } => return Some(Obstacle::NoSpace { next_try }),
    }
    let rooms = rooms?;
    if !rooms.running.contains(&item.coordinator) {
        return Some(Obstacle::CoordinatorStopped);
    }
    if unreachable {
        return Some(Obstacle::Unreachable);
    }
    let pods_only = matches!(need_of, Some(HostNeed::OneOf(pools))
        if pools.iter().eq([&Pool::Pods]));
    if pods_only && rooms.coordinator_waits {
        return Some(Obstacle::CoordinatorFirst);
    }
    let quiet = rooms.quiet_until.filter(|_| pods_only);
    quiet.map(|next_try| Obstacle::NoSpace { next_try })
}

/// The kinds of `need` without a free place, and what outside the board has them when nothing on it
/// does.
fn held_outside(r: &Reckoning<'_>, at: usize, need: &Need) -> Option<Vec<Outside>> {
    need.kinds
        .iter()
        .filter(|k| !k.unknown() && r.free(k, need) == 0)
        .find(|k| !r.leaving(k) && r.holders(k).iter().all(|h| *h == at))
        .map(|k| r.outside(k).into_iter().collect())
}

/// Why the first task `item` keeps no room; none when it keeps what it needs, or needs nothing.
pub fn obstacle(board: &Board, item: &Item) -> Option<Obstacle> {
    if let Some(found) = standing_obstacle(board, item) {
        return Some(found);
    }
    let at = board.items.iter().position(|i| i.id == item.id)?;
    let (need, _) = need(board, item)?;
    held_outside(&Reckoning::of(board), at, &need).map(Obstacle::Outside)
}

/// A first task that keeps room, with the items it waits for itself (research R4).
#[derive(Clone)]
struct Keeper {
    at: usize,
    need: Need,
    waits_for: BTreeSet<usize>,
}

/// Whether the first task that makes `ask` keeps room for it (FR-018).
fn keeps(r: &Reckoning<'_>, ask: &Ask) -> bool {
    let item = &r.board.items[ask.at];
    let blocked = item.open().is_none_or(|o| !o.blocks.is_empty());
    !blocked
        && standing_obstacle(r.board, item).is_none()
        && held_outside(r, ask.at, &ask.need).is_none()
}

/// What `keeper` waits for: the holders of each kind without a free place for it and, for each of
/// them that waits itself, the holders of what that one lacks, the item it comes after and the first
/// tasks that keep what it needs.
fn waited_for(r: &Reckoning<'_>, asks: &[Ask], keeper: &Ask) -> BTreeSet<usize> {
    let lacking = |ask: &Ask| {
        let kinds = ask.need.kinds.iter();
        kinds
            .filter(|k| !k.unknown() && r.free(k, &ask.need) == 0)
            .flat_map(|k| r.holders(k).iter().copied().collect::<Vec<_>>())
            .collect::<Vec<_>>()
    };
    let firsts: Vec<&Ask> = asks
        .iter()
        .filter(|a| matches!(a.class, Class::First(_)) && a.at != keeper.at)
        .collect();
    let mut asks_of: BTreeMap<usize, Vec<&Ask>> = BTreeMap::new();
    for ask in asks {
        asks_of.entry(ask.at).or_default().push(ask);
    }
    let mut found = BTreeSet::new();
    let mut open = lacking(keeper);
    while let Some(at) = open.pop() {
        if at == keeper.at || !found.insert(at) {
            continue;
        }
        let item = &r.board.items[at];
        for ask in asks_of.get(&at).into_iter().flatten() {
            open.extend(lacking(ask));
            for kept in &firsts {
                let kinds = kept.need.kinds.iter();
                if kept.class < ask.class
                    && !found.contains(&kept.at)
                    && kinds
                        .clone()
                        .any(|k| ask.need.takes.iter().any(|t| k.touches(t)))
                    && keeps(r, kept)
                {
                    open.push(kept.at);
                }
            }
        }
        let waits = paused(r.board, item) || item.open().is_some_and(|o| o.slot == Slot::Paused);
        if waits || item.phase() == Some(Phase::Todo) {
            let after = item.after.as_ref();
            open.extend(after.and_then(|a| r.board.items.iter().position(|i| i.id == *a)));
        }
    }
    found
}

/// Each way to take `need`: with several pools, one of those that have a free place.
fn ways(r: &Reckoning<'_>, takes: &[Kind]) -> Vec<Vec<Kind>> {
    let mut ways = vec![Vec::new()];
    for kind in takes {
        let options: Vec<Kind> = match kind {
            Kind::Host(pools) => {
                let one = |p: &Pool| Kind::Host([p.clone()].into());
                let free: Vec<Kind> = pools
                    .iter()
                    .filter(|p| r.pool(p, true) > 0)
                    .map(one)
                    .collect();
                if free.is_empty() {
                    pools.iter().map(one).collect()
                } else {
                    free
                }
            }
            _ => vec![kind.clone()],
        };
        if options.is_empty() {
            continue;
        }
        ways = ways
            .iter()
            .flat_map(|way| {
                options.iter().map(|o| {
                    let mut way = way.clone();
                    way.push(o.clone());
                    way
                })
            })
            .collect();
    }
    ways
}

/// The first task that keeps a place `at` would take with `takes` (FR-017).
fn held_up(
    r: &Reckoning<'_>,
    keepers: &[Keeper],
    at: Option<usize>,
    takes: &[Kind],
) -> Option<usize> {
    if keepers.is_empty() {
        return None;
    }
    let by = |way: &Vec<Kind>| {
        let mut left = r.clone();
        left.take(way);
        for keeper in keepers {
            let waited = at.is_some_and(|at| keeper.waits_for.contains(&at) || at == keeper.at);
            let need = &keeper.need;
            let lacks = need.kinds.iter().any(|k| {
                !k.unknown() && way.iter().any(|t| k.touches(t)) && left.free(k, need) == 0
            });
            if lacks && !waited {
                return Some(keeper.at);
            }
            left.take(&need.kinds);
        }
        None
    };
    let mut held = None;
    for way in ways(r, takes) {
        held = Some(by(&way)?);
    }
    held
}

/// What [`asks`] come to: the first one that the board applies now, and the keepers.
fn walk<'a>(board: &'a Board, asks: &'a [Ask]) -> (Option<&'a Ask>, Vec<Keeper>) {
    let mut r = Reckoning::of(board);
    let mut keepers: Vec<Keeper> = Vec::new();
    for ask in asks {
        let goes =
            r.fits(&ask.need) && held_up(&r, &keepers, Some(ask.at), &ask.need.takes).is_none();
        if goes && ask.step != Step::Elsewhere {
            return (Some(ask), keepers);
        }
        if matches!(ask.class, Class::First(_)) {
            if keepers.iter().all(|k| k.at != ask.at) && keeps(&r, ask) {
                keepers.push(Keeper {
                    at: ask.at,
                    need: ask.need.clone(),
                    waits_for: waited_for(&r, asks, ask),
                });
            }
        } else if goes {
            r.take(&ask.need.takes);
        }
    }
    (None, keepers)
}

/// The first ask that fits, that no first task holds up and that the board applies itself.
pub(super) fn admit(board: &Board) -> Option<Ask> {
    walk(board, &asks(board)).0.cloned()
}

/// The first tasks that keep room now, each by its id and what it keeps a place of.
pub fn keepers(board: &Board) -> Vec<(String, Vec<Kind>)> {
    let asks = asks(board);
    let named = |k: Keeper| (board.items[k.at].id.clone(), k.need.kinds);
    walk(board, &asks).1.into_iter().map(named).collect()
}

/// The keepers that go before the item at `at`, which is a first task or not.
fn before(board: &Board, keepers: Vec<Keeper>, at: Option<usize>) -> Vec<Keeper> {
    let order = |at: usize| board.items[at].first.map(|f| f.order);
    let own = at.and_then(order);
    let earlier = |k: &Keeper| own.is_none_or(|own| order(k.at).is_some_and(|o| o > own));
    keepers.into_iter().filter(earlier).collect()
}

/// The first task that keeps the room which the start of `item` into `target` would take.
pub(super) fn kept_from(board: &Board, item: &Item, target: Phase) -> Option<String> {
    if board.items.iter().all(|i| i.first.is_none()) {
        return None;
    }
    let asks = asks(board);
    let at = board.items.iter().position(|i| i.id == item.id);
    let keepers = before(board, walk(board, &asks).1, at);
    let takes = start_need(board, item, target).takes;
    held_up(&Reckoning::of(board), &keepers, at, &takes).map(|k| board.items[k].id.clone())
}

/// The pools whose next place a first task keeps from `task`, or from a worker without one, each
/// with that first task.
pub fn kept_pools(board: &Board, task: Option<&str>) -> BTreeMap<Pool, String> {
    let Some(rooms) = &board.rooms else {
        return BTreeMap::new();
    };
    if board.items.iter().all(|i| i.first.is_none()) {
        return BTreeMap::new();
    }
    let asks = asks(board);
    let at = task.and_then(|id| board.items.iter().position(|i| i.id == id));
    let keepers = before(board, walk(board, &asks).1, at);
    let r = Reckoning::of(board);
    let kept = |pool: &Pool| {
        let takes = [Kind::Host([pool.clone()].into())];
        let first = held_up(&r, &keepers, at, &takes)?;
        Some((pool.clone(), board.items[first].id.clone()))
    };
    rooms.pools.keys().filter_map(kept).collect()
}

/// The items that wait with their slot for host room, in the order in which they get it, each with
/// whether it may go now: not when a first task keeps the place.
pub fn host_order(board: &Board) -> Vec<(String, bool)> {
    let asks = asks(board);
    let keepers = walk(board, &asks).1;
    let mut r = Reckoning::of(board);
    let mut order = Vec::new();
    for ask in &asks {
        let waits = ask.need.kinds.iter().any(|k| matches!(k, Kind::Host(_)));
        if ask.step != Step::Elsewhere || !waits {
            continue;
        }
        let item = &board.items[ask.at];
        let fits = ask.need.kinds.iter().all(|k| r.free(k, &ask.need) > 0);
        let earlier = before(board, keepers.clone(), Some(ask.at));
        let goes = fits && held_up(&r, &earlier, Some(ask.at), &ask.need.takes).is_none();
        if item.phase() != Some(Phase::Todo) {
            order.push((item.id.clone(), goes));
        }
        if goes {
            r.take(&ask.need.takes);
        }
    }
    order
}

/// A kind of room without a free place for a chosen task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullKind {
    /// The kind.
    pub kind: Kind,
    /// The places held; none are counted for host room beyond those of tasks.
    pub count: u32,
    /// The most, where the board knows it.
    pub limit: Option<u32>,
    /// How many places have to be given back.
    pub short: u32,
    /// What outside the board has one.
    pub outside: BTreeSet<Outside>,
}

/// An item with a place of a full kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taker {
    /// The task.
    pub task: String,
    /// The indices of the full kinds that a hold of it frees a place of.
    pub frees: Vec<usize>,
    /// Whether the chosen task does not come after it.
    pub pickable: bool,
}

/// What the chosen task lacks, and who has it (FR-019).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FirstRoom {
    /// The full kinds; empty when there is room.
    pub full: Vec<FullKind>,
    /// Every task with a place of one of them.
    pub takers: Vec<Taker>,
}

/// Whether `item` comes after `task`, directly or by way of others.
pub fn comes_after(board: &Board, item: &Item, task: &str) -> bool {
    let mut after = item.after.as_deref();
    for _ in 0..=board.items.len() {
        match after {
            Some(id) if id == task => return true,
            Some(id) => after = board.item(id).and_then(|i| i.after.as_deref()),
            None => return false,
        }
    }
    false
}

/// The room that `task` needs and has no free place of, if it is run first now.
pub fn first_room(board: &Board, task: &str) -> FirstRoom {
    let Some(at) = board.items.iter().position(|i| i.id == task) else {
        return FirstRoom::default();
    };
    let item = &board.items[at];
    let Some((need, _)) = need(board, item) else {
        return FirstRoom::default();
    };
    let r = Reckoning::of(board);
    let kinds: Vec<Kind> = need
        .kinds
        .iter()
        .filter(|k| !k.unknown() && r.free(k, &need) == 0)
        .cloned()
        .collect();
    let mut takers: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut full = Vec::new();
    for (index, kind) in kinds.into_iter().enumerate() {
        let holders = r.holders(&kind);
        for holder in holders.iter().filter(|h| **h != at) {
            let other = &board.items[*holder];
            let on_hold = other.open().is_some_and(Open::on_hold);
            if on_hold {
                // It is stopping already.
                continue;
            }
            let frees = takers.entry(*holder).or_default();
            if gives_back(board, other, &kind) {
                frees.push(index);
            }
        }
        let (count, limit) = match r.count(&kind, need.returning) {
            Some((count, most)) => (count, Some(most)),
            None => (u32::try_from(holders.len()).unwrap_or(u32::MAX), None),
        };
        full.push(FullKind {
            short: match limit {
                Some(most) => (count + 1).saturating_sub(most),
                None => u32::from(!r.leaving(&kind)),
            },
            outside: r.outside(&kind),
            count,
            limit,
            kind,
        });
    }
    let takers = takers.into_iter().map(|(holder, frees)| {
        let other = &board.items[holder];
        Taker {
            task: other.id.clone(),
            frees,
            pickable: !comes_after(board, item, &other.id),
        }
    });
    FirstRoom {
        full,
        takers: takers.collect(),
    }
}

/// Whether a hold of `item`, which has a place of `kind`, gives it back: the pod of its worker goes
/// too, whether it still starts or runs (#2968).
fn gives_back(board: &Board, item: &Item, kind: &Kind) -> bool {
    let Kind::Host(pools) = kind else {
        return true;
    };
    let room = |p: &Pool| board.rooms.as_ref().and_then(|r| r.pools.get(p));
    pools
        .iter()
        .filter_map(room)
        .any(|r| r.holders.contains(&item.id))
}

/// What a first task shows while it does not go on (FR-018).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lacks {
    /// Room that tasks of the board have.
    Room(FirstRoom),
    /// Something else: it keeps no room.
    Obstacle(Obstacle),
}

/// What the first task `item` lacks; none while it goes on or its room is free.
pub fn lacks(board: &Board, item: &Item) -> Option<Lacks> {
    match obstacle(board, item) {
        // Shown with the full kinds, which name what is outside.
        Some(Obstacle::Outside(_)) | None => {}
        Some(found) => return Some(Lacks::Obstacle(found)),
    }
    let room = first_room(board, &item.id);
    (!room.full.is_empty()).then_some(Lacks::Room(room))
}

/// Whether `item` asks for the pod of its worker, which was given back.
pub fn asks_for_pod(board: &Board, item: &Item) -> bool {
    let to_host = |k: &Kind| matches!(k, Kind::Host(_));
    is_gone(board, item)
        && item.phase() != Some(Phase::Todo)
        && item.open().is_some_and(|open| {
            let asks = asks_of(board, 0, item, open);
            asks.iter().any(|a| a.need.kinds.iter().any(to_host))
        })
}

/// Whether the worker of `item` waits for the place of its pod and for nothing else (#2968).
pub fn lacks_pod_only(board: &Board, item: &Item) -> bool {
    asks_for_pod(board, item) && waits_for_host(board, item)
}

/// The first unblocked item that holds a slot for a worker whose pod is gone and got no place: it waits
/// for both together (#2956 FR-029).
pub(super) fn slot_without_pod(board: &Board) -> Option<usize> {
    let rooms = board.rooms.as_ref().filter(|r| r.fresh)?;
    board.items.iter().position(|item| {
        rooms.gone.contains(&item.id)
            && wants_session(item, item.judged)
            && item.open().is_some_and(|o| o.blocks.is_empty())
    })
}

/// What a resumed item that waits lacks: the phase it goes to, or host room when the slot is free.
pub(super) fn waits_for_host(board: &Board, item: &Item) -> bool {
    let r = Reckoning::of(board);
    need(board, item).is_some_and(|(need, _)| {
        let slot = |k: &&Kind| !matches!(k, Kind::Host(_));
        let mut slots = need.kinds.iter().filter(slot);
        slots.all(|k| r.free(k, &need) > 0) && need.kinds.iter().any(|k| !slot(&k))
    })
}

#[cfg(test)]
pub(super) mod tests;
