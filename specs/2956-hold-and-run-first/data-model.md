# Data model: Put tasks on hold and run one task first (#2956)

Migration `0034_hold_and_first.sql`, for SQLite and PostgreSQL (the next free number when M1 starts), adds columns with defaults, so
rows of before read as "never held, no mark". `0035_held_worker_pods.sql` comes with M2.

## Core types (`crates/micold-core/src/coordination/board.rs`, new module `board/room.rs`)

| Type | Fields / variants | Notes |
|---|---|---|
| `Slot` (new, replaces `Open.holds_slot`) | `Taken`; `Paused`; `OnHold`; `AfterHold { since }` | `Open::holds_slot()` = `Taken`. `AfterHold`: resumed, waits for room |
| `FirstMark` (new, `Item.first: Option<_>`) | `order: u64` | higher = marked later = goes first |
| `StartState` (new, `Item.start`) | `Ready`; `Failed`; `NoSpace { next_try }` | from `queue_tasks.held`, `last_start` and `room_backoff.quiet_until`, read in the same transaction |
| `Item.away: bool` (new) | its worker's pod was given back | from `worker_pods.state` in the same transaction (M2) |
| `Pool` (new) | `Machine(String)`; `Pods` | where host room is counted |
| `PoolRoom` (new) | `free: u32`, `holders: BTreeSet<task>`, `leaving: u32`, `outside: BTreeSet<Outside>` | `leaving`: places of pods or sessions that are being ended. `Outside`: `UserSessions`, `Coordinators`, `OtherWorkers`, `KeptPods`, `Unreachable` |
| `HostNeed` (new) | `Has`; `OneOf(BTreeSet<Pool>)`; `Unreachable` | per unended item, for when it has work for its worker; an item that is not in `needs` was not looked at yet |
| `Rooms` (new) | `fresh: bool`, `pools`, `needs: BTreeMap<task, HostNeed>`, `coordinator_waits: bool`, `quiet: bool`, `running: BTreeSet<coordinator>`, `rescues: Vec<(unit, since)>` (M2) | made by the watch; `Board.rooms: Option<Rooms>` is the last one in every transaction, `fresh` only in the tick's; `None` until the first look after a boot. The pool `Pods`, `coordinator_waits` and `quiet` are not taken from the look: each board transaction computes them from the rows it reads under the board lock (R5) |
| `Kind` (new) | `Phase { project, phase }`; `AllProjects`; `Host(BTreeSet<Pool>)` | a kind of room |
| `Ask` (new, internal) | `who`, `class`, `needs: Vec<Kind>`, `takes: Vec<Kind>`, `since` | see *Asks* |
| `Obstacle` (new) | `Dependency`, `Blocked`, `CoordinatorStopped`, `StartFailed`, `NoSpace { next_try }`, `CoordinatorFirst`, `Unreachable`, `Outside(Vec<Outside>)` | why a first task keeps no room, for display |
| `Lacks` (new) | `Room { full: Vec<FullKind> }` or `Obstacle` | what a first task shows (FR-018) |

`StartRefusal` gets `OnHold` (`on_hold`) and `KeptForFirst { first }` (`kept_for_first`). `Gate` gets `OnHold` and `NoSlot`: today a
missing slot in REVIEW/SHIP can only mean the dependency.

## State of a hold

```text
              hold                      resume                          all needed room is free
Taken ───────────────▶ OnHold ───────────────────▶ AfterHold ───────────────────────────────▶ Taken (its phase, or the next)
Paused ──────────────▶   ▲                             │  │
AfterHold ───────────────┘◀────────── hold ────────────┘  └── waits only for its dependency ──▶ Paused
Taken ── its pod is away, it needs its worker, and there is no place (M2) ──▶ AfterHold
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

One per item that waits, and one per rescue (M2). `T` is `want.to`, or the present phase without a `want`.

| Item | Class | Needs | Takes |
|---|---|---|---|
| `want` is a return (`Taken`, `Paused` or `AfterHold`) | return | `T` below its bound | `T`; `AllProjects` when `T` is PLAN or IMPLEMENT and the item is not counted there now |
| `Paused`, dependency ready | without a slot | its phase below the limit | the same |
| `AfterHold`, no return, not BLOCKED | without a slot | `T` below the limit; `AllProjects` when `T` is PLAN or IMPLEMENT | the same |
| `Taken`, forward `want`, not BLOCKED, dependency ready | forward | `T` below the limit | `T` |
| first task in TODO | start | the start phase below the limit, `AllProjects` | the same; *carried out elsewhere*: by `first_start_tick` |
| `Taken`, needs its worker, no session, `machine_wait` set (a return whose machine was full) | return | `Host` | `Host`; it keeps its slot as today; *carried out elsewhere*: by `bring_back` |
| rescue of the files of a closed unit (M2) | return | `Host` | `Host` |

- An ask that is *carried out elsewhere* changes nothing on the board when it fits, but its places are taken in the reckoning of that
  `settle`: no ask after it gets them, so host room goes in the order of FR-013 as well. `start_check` asks only the keepers: a start that a
  coordinator makes in the at most 2 s before the tick that brings a return back is admitted as today (SC-010), unless a first task is held up.
- `Host` is added to needs and takes when the item is `AfterHold`, `away` or in TODO, will need its worker in `T` (`wants_session` after the
  move) and `HostNeed` is `OneOf`. A `Host(Pods)` for which a pod has to be made or brought back (a start, an `away` item, a rescue) fits
  only while neither `quiet` nor `coordinator_waits`, whether the item is a first task or not (FR-029: the tries of FR-016). For `settle` such an ask fits only in a transaction with `fresh` rooms; a start is
  judged by `start_check` with the last ones, and the present check at the claim (`accept`, `placement`) has the last word. With `Unreachable`, or when it was not looked at, it waits.
  A BLOCKED `AfterHold` item makes no ask
  (FR-014).
- A first task has class *first* whatever its row says; among them the highest `order`. Then return, without a slot, forward.
- An `AfterHold` item that waits only for its dependency becomes `Paused`.

### Keeping room

`keepers`: first tasks whose ask is not applied, or not carried out yet, **whether it fits now or not**, and for which all of FR-018 holds:
no `Obstacle`, not BLOCKED, and for each needed kind with none free, a task holds a place or one is `leaving` (`Kind::Phase` and `AllProjects`: the items counted there). A holder that is
`OnHold` counts while its session is being stopped on a machine that answers; in M1 the pod of a held worker counts as
`Outside::KeptPods`, since nothing gives it back yet. Host room that was not looked at yet is left out of the judgement.
`waited_for(F)`: the closure of [research R4](research.md). An ask that is no exchange is applied when it fits and no keeper before
it in the order holds it up. The exchange is applied as today for items that need no host room; one that needs it takes part only when
a place is free and not kept. A keeper whose ask fits waits for nobody (its *waited for* is empty), so nobody takes the last place from it
between the tick that found it free and the start; `start_check` refuses with `KeptForFirst` in that time. It does not keep it for ever:
a start that is refused for anything but room is a failed start (`StartFailed`), and one that is refused for room is tried at the next look.

### Invariants (each a generated test over `World`)

1. A phase is above its limit only by the overflow of returns; `AllProjects` is above its limit only by returns and planned items.
2. An `OnHold` item is in no count, and changes only by an ending, a rejection to TODO, or a person's order.
3. When `settle` returns, no ask is left that fits and is held up by no keeper.
4. For each keeper and each kind of which none is free for it, an item holds a place or one is being given back, and no keeper holds
   up that item's own ask (SC-006).
5. A generated board in which something waits moves on when a pending outside event happens (`no_generated_board_locks_up`), else every
   waiting item waits for a person's resume, decision or answer.
6. A board without `OnHold`, `AfterHold` and first marks gives the same changes as the present `settle`: the old function is kept in the
   test module as the oracle.
7. A first task that keeps room and whose ask fitted before a `settle`, or any start that `start_check` admits, still fits after it.
8. A task whose pod found no space is in no phase's count and makes no try until `quiet` ends, without a first mark too.

## Tables

### `queue_tasks`, new columns (0034)

| Column | Type | Meaning |
|---|---|---|
| `on_hold_at` | BIGINT NULL | since when it is on hold; with `holds_slot = 0` this is `Slot::OnHold` |
| `on_hold_by` | TEXT NULL | JSON `{"user": id, "name": name}` or `{"coordinator": id}` |
| `on_hold_for` | TEXT NULL | the first task it made room for |
| `resumed_at` | BIGINT NULL | set: `Slot::AfterHold`. Never set together with `on_hold_at` |
| `hold_note` | TEXT NULL | JSON `{held_at, by, resumed_at, cut_off}`; from the hold until the worker was told (R7) |
| `first_order` | BIGINT NULL | the order of the mark: the tenant's highest + 1, under the board's lock |
| `first_by`, `first_at` | TEXT, BIGINT NULL | who marked it, and when |
| `orders` | BIGINT NOT NULL DEFAULT 0 | +1 at each hold, resume, mark and removal: part of the event keys |

`place()` (orch `board_store.rs`) decodes the four variants and refuses `on_hold_at` with `resumed_at` or with `holds_slot = 1`.

### `units` (0034)

No new column: `parked_at` and `brief_due` say what is needed. A worker held before it got its brief has `brief_due = 1`.

### `worker_pods` (0035, M2)

| Column | Meaning |
|---|---|
| `on_node` INTEGER DEFAULT 0 | its present pod was given a node (R10) |
| `wanted_since` BIGINT NULL | a user asked for the pod of the files of a closed unit |

`attempts`, which counts the failed attempts of a start, is set to 0 with `suspended` and then counts those of the come-back.

## `WorkerState` (M2, `worker_pod.rs`)

| State | Place | Leaves by |
|---|---|---|
| `running` | yes | item on hold and session ended → `suspending` |
| `suspending` (new) | yes | check of unsaved work read or 20 s over, `Effect::Suspend`, instance seen `Suspended` → `suspended`, or `releasing` when the unit is over and nothing is unsaved |
| `suspended` (new) | no | admitted in the tick → `resuming`; unit over → `releasing` when nothing is unsaved. With unsaved work it stays, with `over` set: *files without a pod*. Then: wanted and admitted → `resuming`; discarded → `releasing` |
| `resuming` (new) | yes | `Effect::BringBack`; daemon linked with a certificate that is valid (R15) → `running` (or `kept` when the unit is over); no space → `suspending`, silence begins; held again → `suspending`; third failed attempt → `suspending` and the item BLOCKED `worker_failed` |
| `starting`, `checking`, `kept`, `releasing` | as today | a hold while `starting` ends the start as `cancel_task` does, with the item `OnHold` in TODO |

- `suspending` that was entered from a failed `resuming` makes no new check: the files did not change since the last one.
- The row's change to `resuming` is written in the board's transaction of the tick (`Beside.pods`, expected state `suspended`), with the slot.
  So slot and place are taken together or not at all, and a restart finds both. The place is counted in the same transaction, from the rows
  read under the board lock that an insert takes as well (`worker_pods_store.rs`), so that none is given twice (R5).
- The change to `suspended` clears `room_backoff.quiet_until` when `on_node` was set, and so does the delete of a row.
- `Book.claims` leaves out `suspended`. In the listener, a `Suspended` instance of role `worker` does not count against `maxInstances`; it
  is reported `Suspended` only when its pod is gone, and its next start is checked against the limit before it is scaled up (R9).
- No way out of `resuming` deletes the instance: `Effect::BringBack` and `Effect::Suspend` are the two calls of R9.

## Events and audit

| Event | To | Key | When |
|---|---|---|---|
| `task_on_hold`, `task_resumed`, `task_first`, `task_first_removed` | coordinator | `<event>:<task>:<orders>` | a user did it (FR-023); not for its own call |
| `still_on_hold` | each coordinator with such a task | `still_on_hold:<first>:<orders>:<coordinator>` | the first task ended or lost its mark; names the tasks with `on_hold_for` = it that are still on hold |
| `auto_started`, `auto_start_failed` with `first: true` | coordinator | as today, the failure with `orders` | the runtime started a first task, or could not |
| `resumed` | worker | `resumed:<task>:<held_at>` | R7 |

They are stored in the transaction that makes the change (`Beside.messages`, `Beside.audits`). Audit actions: `task.hold` (with the first
task it was given for), `task.resume`, `task.first`, `task.first_removed`; the actor is the user or the coordinator.
