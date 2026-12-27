# Implementation Plan: Each worker runs in its own pod

**Branch**: `claude/project-thread-91z7pj` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2915-worker-pods/spec.md`

## Summary

A coordinator's `start_task` or `create_worktree` is accepted within 10 seconds and recorded as a *worker pod*. A driver in the
orchestrator then gets a `DaemonInstance` of role `worker`, waits until its daemon is online, clones the project, makes the
worktree and starts the session. When the unit is over the same driver ends the session, asks the daemon what is unsaved,
and releases the pod or keeps it. The driver is a pure state machine fed by observations, as the coordinators' pods have it
(`coordinator_pod.rs`), so a restart of the orchestrator resumes it. The listener learns to run a `worker` instance. Room is
handled by one place book in the orchestrator, with the listener's limit as the backstop.

Decisions and what was rejected: [research.md](research.md) (R1 to R15). Records: [data-model.md](data-model.md).
Interfaces: [contracts/](contracts/).

## Technical Context

**Language/Version**: Rust stable (`rust-toolchain.toml`), TypeScript (`apps/client`)

**Primary Dependencies**: those in the workspace: tokio, kube, sqlx, serde; React Native Web. No new one.

**Storage**: the orchestrator's SQL store (PostgreSQL or SQLite); a claim per worker pod

**Testing**: `cargo test` (core units, `tests/orchestrator` with real daemons, `micold-e2e` on kind), Vitest, Playwright on
Chromium, Firefox and WebKit

**Target Platform**: Linux pods; the kind stack locally

**Project Type**: orchestrator, daemon and listener (one Rust workspace) with a web client and a Helm chart

**Performance Goals**: a call answered in 10 s; a worker running in 180 s; a release in 60 s; a queued task's worker in 240 s
after a close

**Constraints**: additive changes of the instance resource and the client API; no change of the CRD's validation; no text for an
agent names a daemon

**Scale/Scope**: 10 places by default; the driver polls every 2 s while starting or releasing, 10 s otherwise

## Constitution Check

| Principle | |
|---|---|
| I. Test-First | PASS. Each rule below has a test layer (*Test strategy*). Each milestone has an end-to-end test with real daemons over real sockets, and kind rows only for what a cluster alone shows |
| II. Multi-Session | PASS. One pod, home, claim and credential set per worker. The row is durable and scoped by tenant and unit |
| III. Worktrees | PASS. The worktree is made and removed by the application as today. `delete_worktree` gains a check and keeps its confirmation |
| IV. Kubernetes, user-owned data | PASS. Only pods. State is in the store and on claims. No claim with unsaved work goes without a user's confirmation. Nothing leaves the cluster |
| V. One client, Rust core | PASS. Generated types; states as enums; `Lost` and `Kept` cannot be confused with `Running` |
| VI. Linux, three browsers | PASS. Playwright on the three engines, phone width, keyboard |
| VII. Documentation | PASS. The guide changes in the PR of the behaviour (*Documentation*) |
| VIII. Shared components | PASS. One new shared `UnsavedWorkList`; `ConfirmDialog` is reused |

Gate *Task size*: see *Complexity Tracking*. Re-checked after the design: no change.

## Project Structure

```text
specs/2915-worker-pods/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/  agent-tools.md  client-api.md  daemon-and-cluster.md
```

```text
crates/micold-core/src/
├── daemon_instance/reconcile.rs, spec.rs      role worker runs; exact room reasons; default 10
├── orchestrator/worker_pod.rs                 NEW  step(record, seen, bounds)
├── orchestrator/places.rs                     NEW  who gets a place; hold; quiet time
├── orchestrator/unsaved.rs                    NEW  UnsavedWork and its bounds
├── orchestrator/coordinator_pod.rs            waits for room, no attempt spent
├── orchestrator/board.rs, queue.rs            new causes; which tasks are tellable (R7)
├── orchestrator/briefing.rs                   (M2) workers that go on
├── orchestrator/unit_ladder.rs                check_cleanup removed
├── protocol/messages.rs                       CheckUnsavedWork; clone failure reason
└── client_api/messages.rs, classify.rs        views and requests; `changes_daemon`

crates/micold-daemon/src/
├── unsaved_work.rs                            NEW  the git reads and the keeper of saved refs
├── listener/executor.rs                       pod state from PodScheduled and ReplicaFailure
└── orchestrator/
    ├── worker_pods.rs                         NEW  driver: WorkerPorts, tick, run, boot
    ├── worker_calls.rs                        NEW  accept, cancel, close, delete, discard, the daemon guard
    ├── pod_ports.rs                           NEW  what both drivers need, moved from coordinator_hooks.rs
    ├── db/worker_pods.rs                      NEW  rows, places, quiet time, told tasks
    ├── coordinator_calls.rs, queue.rs         one branch each into worker_calls.rs
    ├── coordinator_pods.rs, coordinator_hooks.rs, coordinator_runtime.rs   place, waits, removal
    ├── board_sessions.rs                      skips units with a pod row
    ├── messages.rs                            the look of R7 in `watch_worker_exits`
    ├── db/projects.rs                         a worker pod's project is not deleted
    ├── db/board.rs, messages.rs, units.rs, audit.rs   a board change that also writes the row, unit, message and audit entry
    ├── unit_supervision.rs                    `cleanup` removed
    ├── provisioning/crd.rs, mod.rs            role and parent from the row; RoomPolicy
    └── ws.rs                                  requests and the guard

crates/micold-daemon/tests/orchestrator/worker_pods.rs     NEW  end to end, played listener
crates/micold-e2e/, scripts/e2e/e2e-kind-workers.sh            NEW  rows W1 to W8, shard `workers`
scripts/e2e/e2e-kind-listener.sh (A5), e2e-kind-units.sh (C), ci-kind-checks.txt, ci-kube-shards.json, ci-e2e-map.txt
apps/client/src/features/coordinators/, src/components/UnsavedWorkList.tsx (NEW), e2e/coordinator-workers.spec.ts (NEW)
deploy/helm/micold/values.yaml, ci/overlays/local.yaml, crds/daemontemplates.yaml (generated default)
docs/user-guide/coordinators.md, provisioned-daemons.md, daemon-templates.md, kubernetes-install.md, agent-tools.md
.claude/skills/coordinator/SKILL.md
```

**Structure Decision**: new behaviour lives in new files, and the large files that PR #2880 also changes
(`coordinator_calls.rs`, `directory.rs`, `link_start.rs`) get one call each. That keeps the merge with #2880 and the later
restructure small.

## Design

### 1. Switch

`worker_pods::enabled()` is true when the provisioner is on with the backend `crd` and a template, and the kind tests' switch
that keeps coordinators on existing daemons (`MICOLD_E2E_SHARED_COORDINATORS`, `auth-test-control` builds only) is not set:
the `tokens` release's suites place workers on owner-added daemons. Every new branch asks this one function. When it is false, `candidates_for` and `start_unit` run as today, and no row is made (FR-006, US1.6). Rows that exist when it
turns false are left alone until it is true again (*Life cycle*). Workers without a row (started before the upgrade in a
coordinator's pod) keep today's paths until their units end.

### 2. Accepting a start (FR-001, FR-004, FR-007, FR-012, FR-032)

`worker_calls::accept`, for `start_task` and `create_worktree`:

1. The project's rules and access, as today, with 5 s for GitHub. Every repository has a URL, else `no_repository_url`.
2. The template is read: missing, invalid, no worker entry or retention `keep` is refused with that cause.
3. For a task: `queue::claim` moves the item into its phase.
4. Under the place lock: count the places, judge the hold, insert the row. The insert reads the coordinator's runtime row in
   its own transaction and is refused `removed` when that is `removing` or `removed`, and refused when the project has left the
   registry. A coordinator whose session has not yet ended can still call, so the role check of the call is not enough.
   Refused: the claim is undone (`queue::unclaim`), as for today's failed start; for a removed coordinator the item is then
   cancelled, as the removal does with its TODO items. Whichever of the two ran first, the item ends `cancelled`: a removal that
   completes between the claim and the insert meets a started item with no unit, which the board ends as `cancelled` (6). `told_at` and `last_start` are null then, also when
   the claim itself is refused for a full phase, so the task is told when there is room (R7).
5. The driver is woken. The answer says `starting`.

The template, the place lock and the read of the cluster have 3 s each, GitHub 5 s, and all of them together 8 s, so that the
undo of a claim still fits in the 10 s of the answer. A start that runs out of them is refused `no_capacity`.

A crash between 3 and 4 leaves a started item with no unit and no row: the boot step that exists, `queue::boot`, puts it back into
TODO. It must not do that to a worker that is starting, which has no unit either: `queue::boot` reads the `worker_pods` rows first
and leaves a task alone that a row in `starting` names, whatever the switch of 1 says. It unclaims only a task with no unit and no
such row. The drivers start after it (R2). Two starts of one task: the second one finds the item not in TODO.

### 3. The driver (FR-002, FR-008 to FR-011, FR-013)

One task per row runs `tick` until the row is gone; `worker_pods::boot`, after `queue::boot`, starts one for each row. Each tick
observes (template, provisioned row, link, project listed, session listed, unit state, hold), calls `worker_pod::step`, stores
the record, performs the effects.

| Step | Done when | Fails |
|---|---|---|
| `pod` | the instance's daemon is linked | not online 120 s after it is placed; pod failed; not placed for another reason than room |
| `clone` | every repository is listed as a project | refused or empty: the start ends. Broken off, or 10 min after `online_at`: a failed attempt |
| `workspace`, `session` | `start_unit` with this daemon as the only candidate answered, or its session is already listed | a failed attempt |

**One transaction per change of state**: a change writes the row (`put_if`), the unit, the item, its message and its audit entry
in one transaction, or nothing. `SqlQueueStore::change` (`db/board.rs`) gains a step that runs inside its transaction; a step
that wrote forces the commit, because `change` today rolls back when no item, plan or decision changed. A form that takes the
transaction is needed for the inserts of messages and audit entries, for the unit insert with the id chosen at accept
(`db/units.rs`), for `link_unit` (`db/queue.rs`) and for `mark_removing` (`db/coordinator_runtime.rs`). A `put_if` that finds
another state rolls all of it back.
Only the typed pointer comes after the commit; `untyped` at boot types a lost one again. `untyped` takes coordinators from
units and tasks today; it also takes those of `worker_pods` rows, else a message of a direct `create_worktree` with no unit and
no task would not be typed again.

The id of an attempt's instance is stored in the row before the instance is made; a tick that finds it missing makes it under that
id, so a crash between the two makes no second one.

When the session runs, one such transaction inserts the unit row, links the task, sets `running` and stores `worker_started`.
Then the first prompt is sent and `briefed` set; a tick that finds `running` without `briefed` sends it. The brief is sent at
least once: a crash between the prompt and `briefed` sends the same text again, which is accepted, because the window is one
write and reading the session's history to rule it out is not worth it. After a failure the
instance is removed and seen gone before the next one is made. The third failure ends the start. The listener not running, or an
interrupted start, resumes the same instance and counts nothing.

**Ending a start without a worker**: the item goes to TODO at its old position (the queue keeps `position` for a started
task), `last_start` and `start_cause` are set, `quiet_until` too when the cluster had no room, the row goes to `releasing`, and
`worker_start_failed` or `worker_no_room` is stored: one transaction, before the place is free.

**Cancel** (FR-011): `cancel_task`, the user's cancel, `close_unit`, `delete_worktree` and the coordinator's removal write
`over` and `releasing` with `put_if`, end the item as `cancelled` and, when a user cancelled, store the message: one transaction. A
crash therefore never leaves a started item whose row is already `releasing`, which boot would put into TODO. The provisioner's cancel
token stops a start that is in flight. The driver also ends, as `over=removed`, a `starting` row whose coordinator is
`removing` or `removed`.

### 4. Room and coordinators (FR-013 to FR-016)

`places.rs` decides; [data-model.md](data-model.md), *Places*, has the rules. In `coordinator_pod::step`:

- no instance and no place granted: the record keeps its state with cause `no_place`, no effect;
- `InstanceSeen::Waiting(reason)`: the record keeps its state with that cause, no effect, no attempt;
- the enrol clock of its instance starts when it is placed (R4, R5).

`remove_coordinator` works in both waits, as in every `starting` state today.

**Announcing room** (R7). A look every 10 s, in the capacity watch that exists, sends `capacity_free` for the tasks that can be started and
whose coordinator was not told. It replaces every announcement that exists where worker pods are made: `emit_capacity_free` returns at
once, and the look is the only sender. Three facts keep it from looping or forgetting:

- `told_at` per task, written with the event and cleared by a claim, by a refusal for want of room and by a look at which the task
  cannot be started. The quiet time is not such a reason: it only holds back the sending;
- `last_start = failed` leaves the task out until its coordinator starts it again;
- `quiet_until` for the tenant, set in the transaction that ends a start for want of room in the cluster.

`accept` and the look ask the same two functions, `start_check` and `places::judge`.

### 5. Closing and releasing (FR-017 to FR-019, FR-021, FR-033)

`checking`: the session is stopped when it is idle, or 10 minutes after `over_at`; at once for `delete_worktree`. When it has
ended, `CheckUnsavedWork` is asked. Empty: `releasing`. Else `kept`, with one message, in the transaction that writes `kept`.
The daemon offline: `kept`, unknown, and the check runs when it links.

`kept`: checked every 30 s while the daemon is online, and at the end of a turn. Saved and no turn runs: the session is stopped, the
check is made once more, then `releasing`. The second check closes the gap in which the user's session writes a file.

`releasing`: the session's credentials are revoked, the instance deleted, and looked at every 2 s until the instance is gone (the
listener's finalizer removes the workload, secrets and claim before). A deletion that fails is tried again and the row
stays. The registration is revoked (`enroll_api::revoke_daemon`, called by the driver below the guard of 7), so a daemon that comes back
is refused, and the project placements of that daemon are dropped with it (`SqlProjectStore::reconcile` with an empty list), so that the project
can be deleted again.

A worker instance without a row (its insert was cut off, or the store was restored from a backup): with a parent the boot step finds no
unit for, it is stopped from taking work, checked like a kept one, released when nothing is unsaved, else shown in the owner's list, where
it can be removed.

### 6. Removing a coordinator, discarding (FR-019, FR-020)

`coordinator_runtime::remove` first reads all its workers' unsaved work in parallel, 8 s each. The list holds a worker with
unsaved work, unknown work or a running turn. Not all accepted: the list is the answer and nothing has changed. All accepted, or
the list is empty: under the place lock, which `accept` holds for its insert (2), in one transaction the coordinator is `removing`, every row of it `releasing` with `over=removed` and
`confirmed_by`, the items whose worker was starting are `cancelled`, and the
audit entry is written; then today's removal goes on. A row in `releasing` is never on the list, so a removal that a boot
finishes asks nothing. A start claimed but not yet inserted has no row for that transaction: `board.rs` `ending` gets the
rule that a started item with no unit whose coordinator is removed ends `cancelled`, not `failed` (`Facts::no_unit`, set in
`db/board.rs` `facts_in`). The drivers release the pods; the removal does not wait for them. The audit entry names the user, the
units and the counts and names of what was lost.

A discard does the same for one row, with its audit entry; its unit, when it is not over, is lost (M2, US5.7).

### 7. The guard on worker daemons (FR-028)

`worker_calls::refuse_on_worker(request)` in `ws.rs`, before dispatch. Which requests change a daemon is one function in
`client_api/classify.rs`, `changes_daemon(&RequestBody)`: a `match` without a wildcard, so that a new request does not compile until
somebody classifies it. The list: [contracts/client-api.md](contracts/client-api.md). The driver does not pass the guard: it calls
`LinkDirectory`, the provisioner and `enroll_api` directly.

A project that a `worker_pods` row names cannot be deleted from the registry, from the moment the start is accepted: the store refuses it
`still_placed` in the transaction of the deletion ([data-model.md](data-model.md)). A placement exists only once the clone is listed.

### 8. Restart and loss (FR-022 to FR-026, FR-034), M2

- *Restart*: the pod is made again by its Deployment on its claim. The daemon links, and the session is resumed by the path that
  exists for a restarted daemon. The exit is `LadderCause::Rollout`, so no attempt is spent.
- *Unreachable*: `unlinked_since` older than the relink bound: `BlockCause::Unreachable` and one message; linked again: resumed, mark
  cleared, one message. There is no way from an absence to a loss, for any worker (ledger D38).
- *Lost*: the instance is gone or its status is `Failed` with `IdentityMissing`: the unit is `stopped`, `BlockCause::WorkspaceLost`, one
  message, `releasing` without a check. A unit that is over: only the rest is released. `board_sessions` keeps the mark of a unit it skips.
- Each of these three changes stores its message in the transaction that writes the row, the unit and the mark. It is the only one:
  `board::tell_mark`, which stores `item_blocked` after the commit and again at boot, says nothing for `Unreachable`, nor for
  `WorkspaceLost` when the message `worker_lost:<unit>` exists.
- *The coordinator's own pod is lost*: `units_of` picks units by daemon, so workers in their own pods are not stopped; the briefing
  lists them as running.

Until M2 a worker that is unlinked or lost keeps its row in `running`: nothing is released and the unit looks as an offline
daemon's does today. M1 is safe without M2.

### 9. Client (FR-027, FR-029)

The board item and the children row show the state, the attempt and the cause. A kept row lists the unsaved work and has *Discard*
and *Start session* for owners and operators. The removal dialog lists the workers and asks again when the answer is a new list.
States have text and an icon, are announced in a live region, and the dialogs return the focus.

### Documentation

M1: `coordinators.md` (a pod per worker, starting, waiting, kept pods, removal), `provisioned-daemons.md` (worker daemons in the
list), `daemon-templates.md` (places, the worker entry, the sign-in), `kubernetes-install.md` (memory for a number of workers), `agent-tools.md` and
the coordinator skill (a start is answered at once; wait for the message; do not start again before you are told). M2: what a restart keeps, what a
loss loses, unreachable workers.

## Requirements to design

| Requirement | Where | Tested by |
|---|---|---|
| FR-001, 002, 003 | Design 1 to 3; daemon-and-cluster | core `reconcile`, `worker_pod`; orchestrator; W1 |
| FR-004, 005 | Design 2, 3; R8 | orchestrator (fake git host, token of the project only) |
| FR-006 | Design 1 | existing suites unchanged (SC-009); orchestrator |
| FR-007, 032 | Design 2, 3; agent-tools | core `board`; orchestrator, call answered while the played pod is held back |
| FR-008, 009 | Design 3; R4, R5 | core `worker_pod`, `reconcile`; orchestrator, three pods made |
| FR-010, 014 | Design 4; R7 | core `queue`; orchestrator, the cases under *Test strategy* |
| FR-011 | Design 3 | orchestrator, cancel at each step |
| FR-012, 016 | Design 2, 4; data-model *Places* | core `places`; store, two inserts at once on both databases; W1 |
| FR-013 | Design 3, 4; R4 | core; orchestrator; W4 |
| FR-015 | Design 4 | core `coordinator_pod`, `places`; orchestrator with a paused clock |
| FR-017, 018, 019 | Design 5; R9, R10 | daemon tests on real repositories; orchestrator; W2, W3 |
| FR-020 | Design 6; R11 | orchestrator; Vitest, Playwright |
| FR-021, 026 | Design 3, 5; R1 | orchestrator, restarted in every state |
| FR-022, 023, 024, 034 | Design 8; R12 | core; orchestrator; W5, W6, W8 |
| FR-025 | Design 8 | orchestrator; W8 |
| FR-027, 029 | Design 9; client-api | Vitest, Playwright on three engines, catalogue check |
| FR-028 | Design 7 | orchestrator, one case per request; Playwright |
| FR-030 | *Milestones* | W1 to W8 |
| FR-031 | *Documentation* | user-guide gate, docs build |
| FR-033 | Design 5 | orchestrator |

## Test strategy

| Layer | What |
|---|---|
| Core units | every transition of `worker_pod::step`; `places` under generated sequences (never above the limit, coordinators first); the look of R7 under generated sequences (data-model, invariants 4 and 5); board moves; status objects to reasons |
| Daemon | `CheckUnsavedWork` on real repositories: each kind of unsaved work, a squash merge, a pruned branch, a detached HEAD, a second worktree, a broken repository |
| Store | the new tables on PostgreSQL and SQLite; insert at the limit from two tasks; `put_if` |
| End to end without a cluster | `tests/orchestrator/worker_pods.rs`: real orchestrator, a real daemon per instance (R14). Covers US1 to US5 but for what needs a cluster |
| Announcements, in `worker_pods.rs` with a paused clock, counting `capacity_free` | after three clones that broke off with the daemon online, 0 events for the task in 2 h, 1 for another coordinator's; a fast-path start without room, 0 in 5 min, then 1 for its coordinator and 1 for one whose task was never told, 0 for one whose task was told before; a second one, 0 in 10 min; started again after a failure and refused, 1 when room frees; a limit raised while the orchestrator is down, 1 after boot; a crash before and after the event's transaction, 1; a worker placed or released during the quiet time |
| Removal against a start, in `worker_pods.rs` | a coordinator removed between a start's claim and its insert, and a start called while the coordinator is `removing`: refused `removed`, no row, no pod, the item `cancelled`, also when the removal ended before the undone claim |
| Restart and crash, in `worker_pods.rs` | the orchestrator restarted at each start step, between two attempts, before the instance is made, and with the switch off: one row, one instance, the item still in its phase, no `capacity_free`, no failed attempt; a crash after the claim and before the row: TODO. A crash injected before and after each transaction of Design 3, 5, 6 and 8: item, unit, row and message all changed or none, and after the boot exactly one message |
| Guard and project | one case per request of the contract, and the classifier over every request; a project deleted at each step of a start |
| Kind | `scripts/e2e/e2e-kind-workers.sh`, shard `workers`: rows W1 to W8 of [quickstart.md](quickstart.md). Each has its row in `scripts/ci/ci-kind-checks.txt`: W1, W2 and W4 to W7
`pr`, because their fault is in Kubernetes behaviour, an image or the chart; W3 and W8 `full`, with the in-process keep, discard, restart and recovery tests as
their twins |
| Client | Vitest for the states and dialogs; Playwright on three engines, phone width, keyboard; axe |
| Visual pass | quickstart C |

The seeded fault of each end-to-end test, seen red first: W1 the worker placed on the coordinator's daemon; W2 the claim kept; W3 no
check before the release; W4 `Stuck` read as `Pending`; W5 the claim deleted with the pod; W6 the workload made again on an empty
claim; W7 the template's coordinator limits used; W8 `onUnlinked: replace` applied to workers.

Kind checks that exist and change in M1:

- `e2e-kind-listener.sh` A5 expects no pod and `Pending/Unsupported`. It becomes: a worker instance gets exactly one pod, with the
  limits of the template's worker entry and not the coordinator's, and nothing is left after its deletion. It waits for that, because A6
  counts places. The part on refused fields stays, and so does its `pr` row. Both entries of `ci/listener.yaml` are
  equal today (250m, 256Mi), so the worker's gets values of its own, else the check could not see the difference.
- `e2e-kind-units.sh` C only checks that the unit row exists; both its twins test `check_cleanup`, which goes (R9). The step, its call in
  `e2e-kind-coordinator.sh` and its row go; the rule that replaces it is proven by W2 and W3. The part of the twin on `reset` stays as a test of its own.
- `daemon_instance_crd.rs` and the chart tests expect a default of 4 places: 10.

SC-008's ten minutes are tested in process with a paused clock; kind shows the restart itself.

## Milestones

Two pull requests, in this order. Both close with a green `main` that can be released.

| Milestone | Contents | Requirements | End-to-end proof |
|---|---|---|---|
| **M1 A pod per worker, from start to release** | the migration; listener runs `worker` instances with exact room reasons; places, waits of coordinators; accept, driver, cancel, `queue::boot` beside starting rows; `CheckUnsavedWork`; close, keep, discard; confirmed removal; guard; the changed kind checks; board, children, dialogs; 10 places; guide and skill | FR-001 to 021, 026 (starts, releases and running), 027 (without unreachable), 028, 029, 030, 031 (without restart and loss), 032, 033; US1 (but scenario 4), US2, US3, US4, US5.4, US6; SC-001, 002, 004 to 007, 009 | `worker_pods.rs`; W1 to W4 |
| **M2 A worker survives a restart, and a loss is told** | resume on the claim, unreachable and back, lost, discard of an unreachable worker, the listener's rule for a gone claim, rollout, briefing after a coordinator's loss, memory isolation; guide | FR-022 to 025, 034, 027 and 031 (rest); US1.4, US5; SC-003, 008 | `worker_pods.rs`; W5 to W8; the unit of every item that is done is closed (T059): `merge_gate.rs`, `worker_pods/done.rs`, W2 |

M1 cannot be cut along US1 to US4 without leaving `main` worse than before: pods that are never released fill the template after a
few tasks, and a release without the check destroys work. It is large; `tasks.md` cuts it into tasks of at most a day, each with
its own commit, and the ledger carries the state between sessions.

## Risks

| Risk | Answer |
|---|---|
| PR #2880 changes the same start path (not a blocker) | new files, one call in each shared file; R15 |
| The restructure of the project layout moves the files | M1 merges before or after it, not during |
| #2873, #2820 make kind results unclear | own shard and release (R14) |
| A default install has room for 10 places but not 10 × 6 GiB | FR-013 handles it; the guide says how much memory a number of workers needs |
| A clone per worker costs time and traffic | accepted by the issue; caches are out of scope |
| Listener corrections change what coordinators' instances show | they only make reasons earlier and exact; `coordinator_pod` counts none of the room reasons any more in the same PR |

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| M1 is above 800 changed lines and 15 tasks | start, room and release are only safe together; the user wants few, larger pull requests | a split by story leaves pods without a release, or a release without a check, on `main`; a switch that hides it would be a half-wired feature |
