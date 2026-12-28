# Implementation Plan: Free the pod place of a held or finished worker

**Branch**: `claude/project-thread-cngpjj` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

## Summary

A worker that has no work gives its pod back and keeps its volume, identity and conversation. The pod part is a new column on the worker's
row, beside its state, as #2996 added `resize`: `pod = present | suspending | away | resuming` ([research R1](research.md)). Suspending and
coming back go through the provisioner's `stop` and `start`, which already patch `spec.suspended` and wait for the link. The listener
says in the instance's status whether any pod of it may still run, stops counting a suspended worker instance that has none and checks
the limit before it scales one up. The board asks for the pod of a parked worker as host room (`Pool::Pods`), so slot and place are
taken in one transaction.

## Technical Context

- **Language**: Rust (workspace crates `micold-core`, `micold-orchestrator`), TypeScript + React Native (`apps/client`).
- **Storage**: the SQL store (PostgreSQL and SQLite), migration `0045` in `crates/micold-orchestrator/migrations/{postgres,sqlite}`.
- **Testing**: core unit tests, in-process orchestrator e2e (`crates/micold-orchestrator/tests/orchestrator/`), listener reconcile
  tests, client tests, the kind suite `scripts/e2e/e2e-kind-workers.sh`.
- **Constraints**: a place is free only when its pod is gone; no way of a come-back deletes the instance.
- **Scale**: one template, 10 places by default.

## Constitution Check

| Principle | |
|---|---|
| I. Test-First | PASS: each rule below starts with a failing test at the layer named in *Test strategy*. |
| II. Multi-Session | PASS: all new state is per worker row; restart-safe; concurrency in *Design* 7. |
| III. Worktree Integration | PASS: the worktree stays on the worker's volume; no new non-worktree location. |
| IV. Kubernetes, user-owned data | PASS: pods only; files on the persistent volume, state in the store. |
| V. TS client, Rust core | PASS: `pod` is an enum, so a place cannot be both held and free; client types generated. |
| VI. Linux daemons, web reach | PASS: client change is layout and text only, in the existing row component. |
| VII. Documentation | PASS: user guide and coordinator instructions in the same PR. |
| VIII. Reusable UI | PASS: existing primitives of `apps/client/src/ui/`; `RelativeTime` gains a muted tone there. |
| IX. Standard layout | PASS: new modules are in `coordination/`, the work over time is a step function in `micold-core`, **Start session** stays one use case for web and agent tool, no new interface for one caller, no new top-level folder or chart. |

## Source code

| Path | Change |
|---|---|
| `core/src/coordination/worker_pod.rs` | `PodAt`, new record fields, `Effect`/`Change` additions; `step` hands a row whose pod is not `present` to the new module |
| `core/src/coordination/worker_place.rs` (new) | the rules: when to give back, `suspending`, `away`, `resuming`, attempts |
| `core/src/coordination/places.rs` | `Book` leaves out `away` rows and reserves places for waiting come-backs (M1) |
| `core/src/coordination/board/room.rs` | M1: `PoolRoom.reserved`; M2: the pod in an item's needs, `Step::Pod`, the slot of an item without a pod, `gives_back` |
| `core/src/coordination/board.rs` | M2: `admit` carries out `Step::Pod`, `wait_cause` |
| `core/src/fleet/daemon_instance/{reconcile,spec,crd}.rs`, `deploy/helm/micold/crds/daemoninstances.yaml` | the worker's `Suspended` rules, status `podLeft` |
| `core/src/fleet/provisioning/state.rs` | `Failed -> Stopping` allowed |
| `core/src/access/enroll.rs`, `orch/src/fleet/provisioning/link_outcome.rs` | `was_revoked`; the minter's `enrolled` (#3074) |
| `orch/src/fleet/listener/executor.rs` | `podLeft` observed, `others_counted` by role and pod |
| `orch/src/fleet/provisioning/crd.rs` | give-up of an enrolled worker suspends, never deletes |
| `orch/src/coordination/worker_pods.rs`, `worker_place.rs` (new), `worker_pods_store.rs` | driver: observe, `Effect::GiveBack`/`BringBack`, store |
| `orch/src/coordination/{worker_loss,worker_calls,host_room}.rs` | start session, discard, losses and views without a pod; M1: the pod pool without `away` rows and with reservations; M2: needs of rows without a pod |
| `orch/src/coordination/board_store.rs` | M2: the tick's pod writes |
| `orch/src/coordination/{board_sessions,holds}.rs` | M2: what the tick writes for held and parked workers |
| `core/src/platform/client_api/messages.rs`, `apps/client/src/features/coordination/WorkerPod.tsx`, i18n `en`/`pl` | the row without a pod |
| `docs/user-guide` (coordinators), coordinator instructions | FR-015 |

## Design

### 1. The row (core, [data-model.md](data-model.md))

`state` keeps its meaning (`Running`, `Kept`, ...). `pod` says where its pod is. While `pod != present`, `step` does not run the
rules for a linked or unlinked daemon, so no row is marked unreachable or lost for being away; an absent instance is still lost.

### 2. Giving back

Due when (a resize in flight does not delay it: it is cleared, *Design* 8):

| Worker | Due |
|---|---|
| `Kept` (over, unsaved or unknown) | at once; for a hand-started session after 10 minutes without a turn (FR-010) |
| held (M2) | its session ended, or its daemon away for the relink bound |
| parked, unit `Running` (M2) | only while the board does not want its session (`!wants_session`): no turn, or away for the relink bound; hand-started: 10 idle minutes |

The guard matters: a worker brought back stays parked until `bring_back` saw it live twice and sent its prompt. A failed or stopped unit
of an open task keeps its pod unless it is on hold. All rows of pod, wish, item and mark together are in
[data-model.md](data-model.md#state-table), which the driver and the board both follow.

Then: read unsaved work (20 s bound, stored in `unsaved`/`checked_at`), `pod = suspending`, `Effect::GiveBack` =
`supervisor.stop(id)` (sets `Desired::Stopped`, so no restart starts it). The row is `away` once the instance's status, written for
its current generation, is `Suspended` with `podLeft: false` (*Design* 4); a pod that terminates is still a pod. Only then `away_since` is set, `room_backoff` is
cleared when `on_node`, and the place is free. A row that was `Unreachable` becomes `Running`, its cause cleared, and the coordinator is
told once (`Change::PutAway`); otherwise it is told nothing.

From M2 a hold frees a running worker's place too. So `room.rs::gives_back` counts, for `Pool::Pods`, every holder (today only one
whose pod still starts), its comment no longer says that a run pod stays, and `pods_pool` counts a held row that is not `away` as
`leaving`, not as `Outside::KeptPods`.

### 3. Coming back

`wanted_since` says somebody wants the pod; `resuming` says it has its place. Two ways in:

- **Start session** (`worker_loss::start_session`, finished or parked): sets `wanted_since`, `by_hand`, `attempts = 0`. The driver takes
  the place: `Book::judge(Asks::ComeBack(unit))` under the board lock, and it waits while `kept_host_room(None)` holds `Pool::Pods` for a
  first task. It therefore goes after a waiting coordinator and first tasks, before every other start and before the board's returns,
  the longest waiting first. A user asked, and it has no queue position to rank it by. It is ordered against other **Start session**
  wishes only, never against the board's `wanted_since`: the board counts these wishes as reserved, so ordering both ways would let
  neither go.
  For an open task that, unblocked, waits for a slot or holds one in PLAN or IMPLEMENT, **Start session** only clears the failure
  (below) and the board does the rest with `by_hand = 0`.
- **The board (M2)**, below.

`Effect::BringBack` = `supervisor.start(id)` (unsuspends, expects the link; a returning daemon re-enrols by #3064). `pod = present`,
`attempts = 0`, `wanted_since = None` once it is linked and:

- come-back asked by hand: its session runs. The driver starts it once linked (the code of `start_worker_session`), for a finished and
  for a parked worker, because `bring_back` acts only on a worker the board wants. A start that fails is asked again.
- come-back asked by the board: its session runs or none is due (the `relinked` rule); `bring_back` starts it.

- While the row has `by_hand = 1`, the board's `leave()` (`board_sessions.rs`) may park the unit but stops no session of it: the
  driver ends it after 10 idle minutes (*Design* 2).

- A counted failure (#2915 FR-008): `attempts + 1`, started again, same instance. At 3: `suspending`, then `away` with the cause,
  `wanted_since` and `by_hand` cleared, `attempts` kept at 3. For an open task (M2) the same write sets the unit `Failed` and parks it,
  which is what makes the item BLOCKED `WorkerFailed`; the coordinator is told once.
- The next tick drops the slot of such an item (FR-009): `take_slots` moves an item with `WorkerFailed` whose row has `attempts = 3`
  and `pod != present` from `Slot::Taken`, and only from it, to `Slot::AfterHold`: a held item stays `OnHold`, and the loop ends.
  Blocked and after a hold, it asks for nothing. A `WorkerFailed` of a session that died in a present pod is not this case and keeps
  its slot, as today.
- **Start session** on such a worker sets `attempts = 0`, clears the cause and sets the unit `Running`; the block goes at the next look,
  and the item asks for slot and place together (or, not asking, comes back by hand).
- No room (place, node, quota): `suspending`, `wanted_since` and `by_hand` kept, no attempt, the quiet time begins.
- A new hold, or a unit that ends during the come-back: `suspending`, `wanted_since` and `by_hand` cleared. A want that returns while `suspending` waits until
  `away`: never two pods on one claim.

**The board (M2).** The place is one more kind of room an item needs, so slot and place are taken together.

- *Need* (`host_room::need`), for a unit with a worker row that is not over: `present`, `resuming` -> `Has`; `away` ->
  `OneOf(Pods)`; `suspending` -> `Unreachable`, which is never admitted. A task out of TODO with no unit yet and a `Starting` row of its
  own -> `Has` (today `OneOf(Pods)`, which would ask for a second place).
- *Gone*: `Rooms.gone` is the set of tasks whose unit has a worker row that is not over with `pod` `away` or `suspending`. The new pod
  rules (`Step::Pod`, the pod on the paused and move paths, the slot given up) read it, not the need: a starting worker, and a task
  whose need is unknown because the cluster or unit was not read, are never touched by them.
- *Asks* (`room.rs::need`): today host room is added only for a resumed item, a TODO start and `machine_wait`. It is added also, when
  the task is in `gone` and `works_after`, on the paused path (a paused item that gets its slot), on the move path (a return: failed
  checks, changes asked, conflict; and a forward move into PLAN or IMPLEMENT) and for an item that holds a slot and wants a session.
  The last gets `Step::Pod`, which `admit` carries out by taking the place only. Workers without a pod of their own have no pod need, so
  nothing changes for them.
- *Slot without a pod*: after the admissions of a run with fresh rooms, an item in `gone` that holds a slot, wants a session and was not
  given its pod gives the slot up: `Slot::AfterHold { since: now }`, and it waits for both (#2956 FR-029). This also covers a come-back that
  found no room. A slot is so held only while its pod is `present` or `resuming`. It is the stored state of a resume (`resumed_at`), so
  what reads that applies too, as FR-029 asks: the gate answers `NoSlot`, and input to the worker is refused as `waits_for_room`. A
  BLOCKED item keeps its slot, also with its pod away: blocked and without a slot it would ask no more. If it asks, it still gets
  `Step::Pod`, `resuming` and `wanted_since` like any other.
- *Writes*, in the tick's own transaction: every `away` row with `by_hand = 0` whose task was given its place is written `resuming`
  (`PodWrite` expecting `pod = away`; a write that finds another value rolls the transaction back, and the next tick decides again). A
  row whose task asks and lacks only the place (`waits_for_host`) gets `wanted_since` if it has none; a row with `by_hand = 0` whose
  task asks no more, or lacks a slot too, has it cleared, so a come-back that waits for its phase keeps no place from new starts.
- *Shown*: `wait_cause` answers `Machine` when `waits_for_host` and the item is resumed or asks for a pod, so a paused or returned task
  with a free slot and no place shows that it waits for room, not for its phase. `queue.rs::waiting` takes that answer as today.

### 4. The cluster side

- **Listener** writes the status field `podLeft`: a pod of the instance exists that has not ended, terminating ones included (a
  terminated or evicted one does not count; one on a lost node does until the cluster drops it). While suspended with a pod left it looks
  again. Absent (an older listener or older CRDs) means "may run": nothing is counted free.
- **Listener** (role `worker` only): an instance that is `Suspended` with `podLeft: false` does not count against `maxInstances`; a
  Deployment at 0 replicas is scaled up only below the limit, else `Pending`/`TemplateFull`.
- **`CrdProvisioner::start_instance`**: at its three give-ups (room bound, enrol bound, cancel) a worker's instance is deleted only
  when its daemon certainly never enrolled (the store answers that it has no enrolment). Enrolled, revoked and unreadable suspend it. A
  first start that fails is removed by the worker driver as today. Coordinators and owners keep today's rule.
- `pod_ports::cluster` already leaves suspended instances out; every row but `away` is a claim in the `Book`.

### 5. Finished workers that wrongly stayed (FR-002, FR-003)

- `received`: the repository labels a worker was given, written when its clone step is `Listed`; rows from before get the project's
  repositories at boot. `unsaved_work` asks `received` only; one of them not listed, or `received` unknown, or no repository listed, is
  unknown. Repositories the daemon holds beyond them are checked as today. A project that left the registry no longer stops the check.
- `checking`: `sessions == None` after `last_turn` ends the session and checks.
- An unknown answer is retried for 60 s from `checked_at` (set at the first unknown) before the row is `Kept`.

### 6. Without a pod (FR-011)

Close and merge: `checking` of a row that is `away` uses the stored `unsaved`: nothing and read, then `Releasing`; else `Kept`. Discard,
`delete_worktree` and coordinator removal take what is lost from the row; `Releasing` removes the suspended instance as today.

**Places (M1).** An `away` row is no claim, no holder and nothing outside the board (also a `Kept` one, which today reads as
`Outside::KeptPods`). One function in `places.rs` counts what is held for waiting come-backs (`away` rows with `wanted_since`):
`Asks::Worker { first: false }` leaves all of them free; `Worker { first: true }` none; `ComeBack(unit)`, which only the driver asks
for a **Start session**, leaves free only those of `by_hand` rows that wait longer, never the board's. A waiting coordinator still goes
first. The board gets the count of the `by_hand` rows as `PoolRoom.reserved`, which every ask but a first task's subtracts; its own
returns (M2, `by_hand = 0`) are not in it, the board orders them itself.

### 7. Concurrency and restarts

Every step is in the row and each effect is asked again until seen. `pod` changes are compare-and-set on the old row (`store` returns
`Again`). The last order wins at each tick. `boot()` drives all rows as today; `orphans()` sees away rows as named.

### 8. Resize overlap (#2996)

A row under resize finishes it first, unless it is due for giving back: then `resize` is cleared and it goes `suspending`. The come-back
gets the values in force, which the listener puts in at the scale from 0.

### 9. Client

[contracts/client-api.md](contracts/client-api.md). UI rules (`docs/development/ui-design-rules.md`): R-PRIN-3 (#principles), R-COLOR-1, -2, -4
(#colour-roles), R-SPACE-1..3 (#spacing-scale), R-TYPE-1, -2, -4 (#type-scale-and-roles), R-ICON-1, -2 (#iconography), R-DENS-1 (#density),
R-BTN-1, -2 (#buttons), R-DIALOG-1 (#dialogs), R-STATE-2, -3 (#empty-loading-and-error-states), R-BANNER-1 (#banners). Primitives: `AppText`,
`AppButton`, `AppBanner`, `RelativeTime`, `ConfirmDialog`, `UnsavedWorkList`, `Mark`; no card per row. `WorkerPod.tsx` drops Paper's
`Button`/`Text`. Buttons are text emphasis, Discard first, Start session last. No deviation. A mockup of the row states (wide and 390 px)
precedes the component and goes into the PR. A worker without a pod stays in the user's group, not the collapsed finished one.
The `kept`, `discardBody` and `removeBody` texts stop saying that a pod is kept or removed for a worker without one.

## Requirements to design

| Requirement | Where |
|---|---|
| FR-001, FR-002, FR-003 | Design 2, 5 |
| FR-004 | Design 2, 3; data-model `pod` |
| FR-005 | Design 2, 4, 6; research R3, R5 |
| FR-006 | research R7 |
| FR-007 | Design 3, 6 (places); research R5 |
| FR-008 | Design 3, 4 (#3064) |
| FR-009 | Design 3, 4; research R4 |
| FR-010 | Design 2; `active_at`, `by_hand` |
| FR-011 | Design 6 |
| FR-012, FR-013 | Design 9; contracts |
| FR-014 | Test strategy |
| FR-015 | Source code (docs, instructions); contracts *Agent tools* |
| FR-016 | Design 3: phase limits and slots are unchanged; the place is one more need, and a slot without a pod is given up |

## Test strategy

| Layer | Covers |
|---|---|
| core unit (`worker_place`, `worker_pod`, `places`, `board`) | due rules, transitions, attempts, last order, Book counts and reservation (first task exempt, order of come-backs). M2, each with 0 and 1 free places: failed checks, changes asked, conflict, paused, a holding slot with its pod away, slot given up, the wait shown; a hold's `gives_back` of a running worker's place; a starting worker with 0 free places keeps its slot; a **Start session** and an older board return with 1 free place: the first goes; third failed come-back drops the slot; readmitted and still parked is not given back |
| listener reconcile tests | `podLeft` with a deleting pod on a suspended worker (not free, still counted), counting, limit at scale-up |
| `crd_provisioner.rs` | at each of the three give-ups: enrolled, revoked and unreadable workers are suspended, a never enrolled one deleted |
| in-process e2e (`tests/orchestrator/worker_pods/done.rs`, `hold.rs`, `merged.rs`) | M1: kept worker gives its place, comes back, saves, goes; discard and merge without a pod; FR-002, FR-003; upgrade rows. M2: hold past certificate expiry, resume; CI failed and green; paused; unreachable held worker; **Start session** on a paused task's worker: the session runs, then the pod goes after 10 idle minutes |
| store migration tests | `0045` on both stores |
| client tests, geometry gates | the row states, en and pl, 390 px |
| kind (`e2e-kind-workers.sh`) | the pod goes, the claim stays, the freed place runs another worker under `maxInstances`, the come-back finds the file |

SC-001 and SC-004 are asserted by the in-process e2e with the stand's clock; SC-005 by the unchanged suites for orchestrators without pods.
[quickstart.md](quickstart.md) has the manual pass.

## Documentation

`daemon-templates.md`: apply the CRDs before this upgrade, without them no place is freed. User guide, coordinators: what takes a place, what **Workers** shows, Start session and Discard without a pod. Coordinator instructions:
a worker without a pod is not lost; do not start its work again.

## Milestones

| | Content | Leaves main working |
|---|---|---|
| M1 | Design 1, 2 (`Kept` only), 3 (Start session), 4 to 9 for finished workers, with the places rules of 6 (`places.rs`, `pods_pool`, `PoolRoom.reserved`); FR-001 to 003, 005, 006, 008 to 013 as far as they concern them; kind test | yes: held and parked keep their pods, as today |
| M2 | held and parked workers: Design 2, 3 (board and by-hand start of a parked worker), `room.rs` (needs, `Step::Pod`, slot given up, `gives_back`), `host_room.rs`; FR-004, 007, 014, 016 | yes |

Two PRs. One would put the listener, the provisioner, the row's rules, the board's admission and the client into a single review.

## Overlaps

- PR #3068 (#3008, use cases) changes `fleet/directory.rs` and `platform/ws.rs`, not `coordination/`; `ws.rs` may conflict on merge.
- Coordinator worker tuning (#2996) shares `worker_pod.rs` and `worker_pods.rs`; merge `origin/main` before each milestone.
- The idle-worker archive thread reads `away_since` and `active_at`; `Releasing` is unchanged.
- Migration number `0045`: `0042` went to #2996, `0043` to #3072 and `0044` to #2900 first. Take the next free one if this one is taken too.

## Risks

- A listener or CRDs older than the orchestrator write no `podLeft`: no worker's place is freed until both are upgraded. Nothing is
  lost by it.
- `supervisor.stop` of a start that is under way only cancels it; the driver asks again until the row is `Stopped`.

## Complexity Tracking

None.
