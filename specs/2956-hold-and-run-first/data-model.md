# Data model: Put tasks on hold and run one task first (#2956)

Migration `0035_hold_and_first.sql`, for SQLite and PostgreSQL (the next free number when M1 starts), adds columns with defaults, so
rows of before read as "never held, no mark". All of this file is M1; M2 is open ([research R9](research.md)).

## Core types (`crates/micold-core/src/coordination/board.rs`, new module `board/room.rs`)

| Type | Fields / variants | Notes |
|---|---|---|
| `Slot` (new, replaces `Open.holds_slot`) | `Taken`; `Paused`; `OnHold`; `AfterHold { since }` | `Open::holds_slot()` = `Taken`. `AfterHold`: resumed, waits for room |
| `FirstMark` (new, `Item.first: Option<_>`) | `order: u64` | higher = marked later = goes first |
| `StartState` (new, `Item.start`) | `Ready`; `Failed`; `NoSpace { next_try }` | from `queue_tasks.held`, `last_start` and `room_backoff.quiet_until`, read in the same transaction |
| `Item`, more fields | `fast_path`, `judged`, `machine_wait` | the start phase, whether the worker has work after a resume, and the ask of a return whose machine was full are read from them |
| `Pool` (new) | `Machine(String)`; `Pods` | where host room is counted |
| `PoolRoom` (new) | `free: u32`, `holders: BTreeSet<task>`, `leaving: u32`, `outside: BTreeSet<Outside>`, `starting: BTreeSet<task>` | `starting`: the holders of `Pods` whose `worker_pods` row is `starting`, read from the rows under the board lock. `leaving`: places of pods or sessions that are being ended. `Outside`: `UserSessions`, `Coordinators`, `OtherWorkers`, `KeptPods`, `Unreachable` |
| `HostNeed` (new) | `Has`; `OneOf(BTreeSet<Pool>)`; `Unreachable` | per unended item, for when it has work for its worker; an item that is not in `needs` was not looked at yet |
| `Rooms` (new) | `fresh: bool`, `pools`, `needs: BTreeMap<task, HostNeed>`, `coordinator_waits: bool`, `quiet_until: Option<i64>` (set while no pod is tried; *quiet* below), `running: BTreeSet<coordinator>` | made by the watch; `Board.rooms: Option<Rooms>` is the last one in every transaction, `fresh` only in the tick's; `None` until the first look after a boot. The pool `Pods`, `coordinator_waits` and `quiet` are not taken from the look: each board transaction computes them from the rows it reads under the board lock (R5) |
| `Kind` (new) | `Phase { project, phase }`; `AllProjects`; `Host(BTreeSet<Pool>)` | a kind of room |
| `Ask` (new, internal) | `who`, `class`, `needs: Vec<Kind>`, `takes: Vec<Kind>`, `since` | see *Asks* |
| `Obstacle` (new) | `Dependency`, `Blocked`, `CoordinatorStopped`, `StartFailed`, `NoSpace { next_try }`, `CoordinatorFirst`, `Unreachable`, `Outside(Vec<Outside>)` | why a first task keeps no room, for display. Made by `obstacle(board, rooms, item)`, see *Keeping room* |
| `Lacks` (new) | `Room { full: Vec<FullKind>, takers }` or `Obstacle` | what a first task shows (FR-018) |

`StartRefusal` gets `OnHold` (`on_hold`) and `KeptForFirst { first }` (`kept_for_first`). `Gate` gets `OnHold` and `NoSlot`: today a
missing slot in REVIEW/SHIP can only mean the dependency.

## State of a hold

```text
              hold                      resume                          all needed room is free
Taken ───────────────▶ OnHold ───────────────────▶ AfterHold ───────────────────────────────▶ Taken (its phase, or the next)
Paused ──────────────▶   ▲                             │  │
AfterHold ───────────────┘◀────────── hold ────────────┘  └── waits only for its dependency ──▶ Paused
```

- In TODO a resume gives `Taken` at once: TODO has no limit.
- An `OnHold` or `AfterHold` item ends like any other (`ending`), but `OnHold` never by `DoneWithoutPr`.
- A start that a hold stops (FR-031) enters TODO with the new `MoveCause::HeldAtStart`, `OnHold`.
- `RejectedToTodo` is the only other move of an `OnHold` item: it enters TODO and stays `OnHold`. `Item::enter` keeps `OnHold`.
- Hold clears `first` and `AfterHold`; it changes neither `bounces`, `blocks`, `want.since`, position nor evidence. A hold of a held item
  and a resume of one that is not held change nothing and answer the row.
- Resume of an item whose unit is `failed` or `stopped`: the unit is set to `running` and parked, in the same transaction.

### `observe` and `absorb` for `OnHold`

`absorb` stores `blocks` and `want` (shown), and does not touch `bounces`, does not remove `BounceLimit` for green checks and reports
no `void`. A user's answer about failed checks (`let_go`) resets the count as today: a person ordered it. `Advanced.blocked`,
`no_checks`, `overdue` and `unapproved` leave out `OnHold` items; at the resume, a mark that was set during the hold and still stands
is in `blocked` once.

### Asks

One per item that waits. `T` is `want.to`, or the present phase without a `want`.

| Item | Class | Needs | Takes |
|---|---|---|---|
| `want` is a return (`Taken`, `Paused` or `AfterHold`) | return | `T` below its bound | `T`; `AllProjects` when `T` is PLAN or IMPLEMENT and the item is not counted there now |
| `Paused`, dependency ready | without a slot | its phase below the limit | the same; with a forward `want` it also makes the row below, as today: it can move on while its phase is full |
| `AfterHold`, no return, not BLOCKED | without a slot | `T` below the limit; `AllProjects` when `T` is PLAN or IMPLEMENT | the same |
| `Taken`, forward `want`, not BLOCKED, dependency ready | forward | `T` below the limit | `T` |
| first task in TODO without an `Obstacle` and not BLOCKED | start | the start phase below the limit, `AllProjects` | the same; *carried out elsewhere*: by `first_start_tick` |
| `Taken`, needs its worker, no session, `machine_wait` set (a return whose machine was full) | return | `Host` | `Host`; it keeps its slot as today; *carried out elsewhere*: by `bring_back` |

- An ask that is *carried out elsewhere* changes nothing on the board when it fits, but its places are taken in the reckoning of that
  `settle`: no ask after it gets them, so host room goes in the order of FR-013 as well. `start_check` asks only the keepers: a start that a
  coordinator makes in the at most 2 s before the tick that brings a return back is admitted as today (SC-010), unless a first task is held up.
- `Host` is added to needs and takes when the item is `AfterHold` or in TODO, will need its worker in `T` (`wants_session` after the
  move) and `HostNeed` is `OneOf`. A started worker with a pod of its own keeps it, so it `Has` its host room. `Host(Pods)` is the need of a start only, and fits
  only while neither `quiet` nor `coordinator_waits`, whether the item is a first task or not. For `settle` such an ask fits only in a transaction with `fresh` rooms; a start is
  judged by `start_check` with the last ones, and the present check at the claim (`accept`, `placement`) has the last word. With `Unreachable`, or when it was not looked at, it waits.
  A BLOCKED `AfterHold` item makes no ask
  (FR-014).
- A first task has class *first* whatever its row says; among them the highest `order`. Then return, without a slot, forward. Returns and
  forward moves keep today's order (by group `(project, phase)` in key order, within a group `first()`); without a slot, the longest wait.
- A first task in TODO with an `Obstacle` (see *Keeping room*) makes no ask: it takes no place in the reckoning, so a resumed item
  behind it gets the room, also the one it comes after.
- An `AfterHold` item that waits only for its dependency becomes `Paused`.

### Keeping room

`keepers`: first tasks whose ask is not applied, or not carried out yet, **whether it fits now or not**, and for which all of FR-018 holds:
no `Obstacle`, not BLOCKED, and for each needed kind with none free, a task holds a place or one is `leaving` (`Kind::Phase` and `AllProjects`: the items counted there). A holder that is
`OnHold` counts while its session is being stopped on a machine that answers; the pod of a held worker counts as
`Outside::KeptPods`, since nothing gives it back. Host room that was not looked at yet is left out of the judgement.
`waited_for(F)`: the closure of [research R4](research.md). An ask that is no exchange is applied when it fits and no keeper before
it in the order holds it up. The exchange is applied as today for items that need no host room; one that needs it takes part only when
a place is free and not kept. A keeper whose ask fits waits for nobody (its *waited for* is empty), so nobody takes the last place from it
between the tick that found it free and the start; `start_check` refuses with `KeptForFirst` in that time.

It does not keep it for ever. Every refusal of `start_check` is either about room or an obstacle, so a first task in TODO that
`first_start_pick` would pass over keeps nothing:

| `StartRefusal` | For keeping |
|---|---|
| `NoCapacity`, `KeptForFirst` | room: it keeps, unless FR-018 says that no task of the board has that room |
| `TaskWaiting` | `Dependency` |
| `TaskBlocked` | `Blocked` |
| `ProjectNotAssigned` | `Blocked`: the board marks a task in TODO whose project is not in its coordinator's selection BLOCKED `project_unselected` at each look (`Facts.project_unselected`), and takes the mark away when it is assigned again |
| `OnHold`, `UnknownTask`, `TaskRunning`, `TaskFinished` | not a first task in TODO |

`Outside(kinds)` is the obstacle of a first task whose lacking room only something outside the board has.
`obstacle` matches on `StartRefusal` with no wildcard, so a refusal that is added later has to be put in this table. What `start_check` admits and the
start then refuses is a failed start (`StartFailed`), or, for room, tried at the next look: look and claim count with the same functions
(`placement::room`, `Book`), so they differ only by what changed in between.

### `first_room`

`Taker.frees` holds the index of each full kind that holding the taker gives a place of. It holds the index of a `Pods` room exactly for a taker whose `worker_pods` row is
`starting` and has a place: holding it ends the start and releases its pod (FR-031). A worker that has run keeps its pod on hold in M1
(plan, Design 7), so such a taker frees no place for a pod. Such a taker is listed all the same, with the other full kinds
it frees, also when that is none. Tests: all places for pods are held by running workers and the chosen task lacks only a pod: no taker frees it, and no picks are
enough; with one worker still starting, picking it is enough.

### Invariants (each a generated test over `World`)

1. A phase is above its limit only by the overflow of returns; `AllProjects` is above its limit only by returns and planned items.
2. An `OnHold` item is in no count, and changes only by an ending, a rejection to TODO, or a person's order.
3. When `settle` returns, no ask that the board applies itself is left that fits in the room the asks before it leave and that no keeper holds
   up. An ask that is carried out elsewhere may be left: a first task in TODO that fits stands until it is started.
4. For each keeper and each kind of which none is free for it, an item holds a place or one is being given back, and no keeper holds
   up that item's own ask (SC-006).
5. A generated board in which something waits moves on when a pending outside event happens (`no_generated_board_locks_up`), else every
   waiting item waits for a person's resume, decision or answer.
6. A board without `OnHold`, `AfterHold` and first marks gives the same changes as the present `settle`: the old function is kept in the
   test module as the oracle. One difference is meant (FR-013): tasks paused for their dependency that compete across groups go by the
   longest wait, not by the group's key; the generated comparison has at most one such group with room to compete for.
7. `settle` on a settled board with the same facts changes nothing. So a first task whose ask fits there, and every start that `start_check` admits
   there, still fits when the start asks. While facts change, only a first task that was marked later takes room that a keeper's ask fitted in.
8. A task whose pod found no space is in no phase's count and makes no try until `quiet` ends, without a first mark too.
9. A first task in TODO that `start_check` refuses for anything but room keeps none and takes none. A generated board has one whose
   dependency is resumed and waits for the very phase and `AllProjects` place the first task would take: the dependency gets it.

## Tables

### `queue_tasks`, new columns (0035)

| Column | Type | Meaning |
|---|---|---|
| `on_hold_at` | BIGINT NULL | since when it is on hold; with `holds_slot = 0` this is `Slot::OnHold` |
| `on_hold_by` | TEXT NULL | JSON `{"user": id, "name": name}` or `{"coordinator": id}` |
| `on_hold_for` | TEXT NULL | the first task it made room for |
| `resumed_at` | BIGINT NULL | set: `Slot::AfterHold`. Never set together with `on_hold_at` |
| `hold_note` | TEXT NULL | JSON `{held_at, by, resumed_at, cut_off, told}`; `told`: once the worker was told (R7), the last move and report that this covered, so that no boot tells them again |
| `first_order` | BIGINT NULL | the order of the mark: the tenant's highest + 1, under the board's lock |
| `first_by`, `first_at` | TEXT, BIGINT NULL | who marked it, and when |
| `orders` | BIGINT NOT NULL DEFAULT 0 | +1 at each hold, resume, mark and removal: part of the event keys |

`place()` (orch `board_store.rs`) decodes the four variants and refuses `on_hold_at` with `resumed_at` or with `holds_slot = 1`.

### `units` (0035)

No new column: `parked_at` and `brief_due` say what is needed. A worker held before it got its brief has `brief_due = 1`.

### `worker_pods` (0035)

| Column | Meaning |
|---|---|
| `on_node` INTEGER NOT NULL DEFAULT 0 | its present pod was given a node by the cluster: the instance's state is `AwaitLink` with no `waiting`, or `Running`, as `placed()` of `worker_pods_store.rs` reads it, linked or not ([research R10](research.md)); 0 again when the instance is seen waiting for room or the start ends `Failure::NoRoom`; the migration sets 1 where `running_since` is set |

The delete of a row with `on_node`, and the removal of its pod for a further attempt, clear `room_backoff.quiet_until`; a further attempt starts at `on_node` = 0. The states of the row stay as they are. A hold while it is `starting` ends the start
as `cancel_task` does, with the item `OnHold` in TODO (FR-031). A held worker whose pod runs stays `running`, as a parked one, and #2915 FR-019 holds
for its unsaved work when its unit is closed.

## Events and audit

| Event | To | Key | When |
|---|---|---|---|
| `task_on_hold`, `task_resumed`, `task_first`, `task_first_removed` | coordinator | `<event>:<task>:<orders>` | a user did it (FR-023); not for its own call |
| `still_on_hold` | each coordinator with such a task | `still_on_hold:<first>:<orders>:<coordinator>` | the first task ended or lost its mark; names the tasks with `on_hold_for` = it that are still on hold |
| `auto_started`, `auto_start_failed` with `first: true` | coordinator | as today, the failure with `orders` | the runtime started a first task, or could not |
| `resumed` | worker | `resumed:<task>:<held_at>` | R7 |

They are stored in the transaction that makes the change (`Beside.messages`, `Beside.audits`). Audit actions: `task.hold` (with the first
task it was given for), `task.resume`, `task.first`, `task.first_removed`; the actor is the user or the coordinator.
