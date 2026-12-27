# Implementation Plan: Free the pod place of a held or finished worker

**Branch**: `claude/project-thread-cngpjj` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

## Summary

A worker that has no work gives its pod back and keeps its volume, identity and conversation. The pod part is a new column on the worker's
row, beside its state, as #2996 added `resize`: `pod = present | suspending | away | resuming` ([research R1](research.md)). Suspending and
coming back go through the provisioner's `stop` and `start`, which already patch `spec.suspended` and wait for the link. The listener
stops counting a suspended worker instance that has no pod and checks the limit before it scales one up. The board asks for the pod of a
parked worker as host room (`Pool::Pods`), so slot and place are taken in one transaction.

## Technical Context

- **Language**: Rust (workspace crates `micold-core`, `micold-orchestrator`), TypeScript + React Native (`apps/client`).
- **Storage**: the SQL store (PostgreSQL and SQLite), migration `0042` in `crates/micold-orchestrator/migrations/{postgres,sqlite}`.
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

## Source code

| Path | Change |
|---|---|
| `core/src/coordination/worker_pod.rs` | `PodAt`, new record fields, `Effect`/`Change` additions; `step` hands a row whose pod is not `present` to the new module |
| `core/src/coordination/worker_place.rs` (new) | the rules: when to give back, `suspending`, `away`, `resuming`, attempts |
| `core/src/coordination/places.rs` | `Book` leaves out `away` rows and reserves places for waiting come-backs |
| `core/src/coordination/board/room.rs` | M2: a failed or roomless come-back gives up the slot |
| `core/src/fleet/daemon_instance/{reconcile,spec}.rs` | the worker's `Suspended` rules |
| `core/src/fleet/provisioning/state.rs` | `Failed -> Stopping` allowed |
| `core/src/access/enroll.rs` | `is_enrolled` |
| `orch/src/fleet/listener/executor.rs` | `others_counted` by role and pod |
| `orch/src/fleet/provisioning/crd.rs` | give-up of an enrolled worker suspends, never deletes |
| `orch/src/coordination/worker_pods.rs`, `worker_place.rs` (new), `worker_pods_store.rs` | driver: observe, `Effect::GiveBack`/`BringBack`, store |
| `orch/src/coordination/{worker_loss,worker_calls,host_room}.rs` | start session, discard, losses and views without a pod; M2: rooms |
| `orch/src/coordination/{board_sessions,holds}.rs` | M2: what the tick writes for held and parked workers |
| `core/src/platform/client_api/messages.rs`, `apps/client/src/features/coordination/WorkerPod.tsx`, i18n `en`/`pl` | the row without a pod |
| `docs/user-guide` (coordinators), coordinator instructions | FR-015 |

## Design

### 1. The row (core, [data-model.md](data-model.md))

`state` keeps its meaning (`Running`, `Kept`, ...). `pod` says where its pod is. While `pod != present`, `step` does not run the
rules for a linked or unlinked daemon, so no row is marked unreachable or lost for being away; an absent instance is still lost.

### 2. Giving back

Due when, with `resize == None`:

| Worker | Due |
|---|---|
| `Kept` (over, unsaved or unknown) | at once; for a hand-started session after 10 minutes without a turn (FR-010) |
| held (M2) | its session ended, or its daemon away for the relink bound |
| parked (M2) | parked and no turn, or away for the relink bound; hand-started: 10 idle minutes |

Then: read unsaved work (20 s bound, stored in `unsaved`/`checked_at`), `pod = suspending`, `Effect::GiveBack` =
`supervisor.stop(id)` (sets `Desired::Stopped`, so the instance is no claim and no restart starts it). The row is `away` once the
instance's status is `Suspended` with no `pod_name` (the `gone` rule of `SizesSeen`). Only then `away_since` is set, `room_backoff` is
cleared when `on_node`, and the place is free. A row that was `Unreachable` becomes `Running`, its cause cleared, and the coordinator is
told once (`Change::PutAway`); otherwise it is told nothing.

### 3. Coming back

`wanted_since` says somebody wants the pod; `resuming` says it has its place. Two ways in:

- **Start session** (`worker_loss::start_session`, finished or parked): sets `wanted_since`, `by_hand`, `attempts = 0`. The driver takes a
  place with `Book::judge` under the board lock, in the order of `wanted_since`, after a waiting coordinator and behind a first task.
- **The board (M2)**: `host_room::need` answers `OneOf(Pods)` for an open task whose pod is not `present`/`resuming`; the tick's
  transaction writes `resuming` beside the slot (`Beside.pods`, expected `away`), or `wanted_since` while the task waits.

`Effect::BringBack` = `supervisor.start(id)` (unsuspends, expects the link; a returning daemon re-enrols by #3064). Linked, and the
session runs or none is due (the `relinked` rule), gives `pod = present`, `attempts = 0`, `wanted_since = None`. For a finished worker
the driver starts the session once linked (the code of `start_worker_session`); a parked one is started by the board's `bring_back`.

- A counted failure (#2915 FR-008): `attempts + 1`, started again, same instance. At 3: `suspending`, then `away` with the cause; an open
  task is BLOCKED `WorkerFailed` with its unit parked and its slot given up (M2); the coordinator is told once.
- No room (place, node, quota): `suspending`, `wanted_since` kept, no attempt, the quiet time begins. M2: the task gives up its slot
  and waits, as #2956 FR-029.
- A new hold or a closed unit: `suspending`. A want that returns while `suspending` waits until `away`: never two pods on one claim.

### 4. The cluster side

- **Listener** (role `worker` only): an instance that is `Suspended` with no pod does not count against `maxInstances`; a Deployment at
  0 replicas is scaled up only below the limit, else `Pending`/`TemplateFull`.
- **`CrdProvisioner::start_instance`**: at its three give-ups (room bound, enrol bound, cancel) a worker whose daemon has enrolled is
  suspended, not deleted (as #3064 does for an expired certificate). A first start that fails is removed by the worker driver as today.
- `pod_ports::cluster` already leaves suspended instances out; a `suspending` row is still a claim in the `Book`.

### 5. Finished workers that wrongly stayed (FR-002, FR-003)

- `received`: the repository labels a worker was given, written when its clone step is `Listed`; rows from before get the project's
  repositories at boot. `unsaved_work` asks `received` only; one of them not listed, or `received` unknown, or no repository listed, is
  unknown. Repositories the daemon holds beyond them are checked as today. A project that left the registry no longer stops the check.
- `checking`: `sessions == None` after `last_turn` ends the session and checks.
- An unknown answer is retried for 60 s from `checked_at` (set at the first unknown) before the row is `Kept`.

### 6. Without a pod (FR-011)

Close and merge: `checking` of a row that is `away` uses the stored `unsaved`: nothing and read, then `Releasing`; else `Kept`. Discard,
`delete_worktree` and coordinator removal take what is lost from the row; `Releasing` removes the suspended instance as today.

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
| FR-005 | Design 2, 4; research R3, R5 |
| FR-006 | research R7 |
| FR-007 | Design 3; research R5 |
| FR-008 | Design 3, 4 (#3064) |
| FR-009 | Design 3, 4; research R4 |
| FR-010 | Design 2; `active_at`, `by_hand` |
| FR-011 | Design 6 |
| FR-012, FR-013 | Design 9; contracts |
| FR-014 | Test strategy |
| FR-015 | Source code (docs, instructions); contracts *Agent tools* |
| FR-016 | Design 3: the tick's phase rules are unchanged, only `need` differs |

## Test strategy

| Layer | Covers |
|---|---|
| core unit (`worker_place`, `worker_pod`, `places`, `board`) | due rules, transitions, attempts, last order, Book counts and reservation, slot given up |
| listener reconcile tests | counting, limit at scale-up |
| `crd_provisioner.rs` | enrolled worker is suspended at all three give-ups |
| in-process e2e (`tests/orchestrator/worker_pods/away.rs`, `done.rs`, `hold.rs`) | M1: kept worker gives its place, comes back, saves, goes; discard and merge without a pod; FR-002, FR-003; upgrade rows. M2: hold past certificate expiry, resume; CI failed and green; paused; unreachable held worker |
| store migration tests | `0042` on both stores |
| client tests, geometry gates | the row states, en and pl, 390 px |
| kind (`e2e-kind-workers.sh`) | the pod goes, the claim stays, the freed place runs another worker under `maxInstances`, the come-back finds the file |

SC-001 and SC-004 are asserted by the in-process e2e with the stand's clock; SC-005 by the unchanged suites for orchestrators without pods.
[quickstart.md](quickstart.md) has the manual pass.

## Documentation

User guide, coordinators: what takes a place, what **Workers** shows, Start session and Discard without a pod. Coordinator instructions:
a worker without a pod is not lost; do not start its work again.

## Milestones

| | Content | Leaves main working |
|---|---|---|
| M1 | Design 1, 2 (`Kept` only), 3 (Start session), 4 to 9 for finished workers; FR-001 to 003, 005, 006, 008 to 013 as far as they concern them; kind test | yes: held and parked keep their pods, as today |
| M2 | held and parked workers: Design 2, 3 (board), `room.rs`, `host_room.rs`; FR-004, 007, 014, 016 | yes |

Two PRs. One would put the listener, the provisioner, the row's rules, the board's admission and the client into a single review.

## Overlaps

- PR #3068 (#3008, use cases) changes `fleet/directory.rs` and `platform/ws.rs`, not `coordination/`; `ws.rs` may conflict on merge.
- Coordinator worker tuning (#2996) shares `worker_pod.rs` and `worker_pods.rs`; merge `origin/main` before each milestone.
- The idle-worker archive thread reads `away_since` and `active_at`; `Releasing` is unchanged.
- Migration number `0042`: take the next free one at implementation.

## Risks

- A listener older than the orchestrator still counts suspended instances: a new worker waits as `TemplateFull` until both are upgraded
  (one chart, so only during a rollout).
- `supervisor.stop` of a start that is under way only cancels it; the driver asks again until the row is `Stopped`.

## Complexity Tracking

None.
