# Research: each worker runs in its own pod (#2915)

All paths are under `crates/` unless they start elsewhere. "Verified" means read in the tree at the spec's base.

## R1. One pure state machine per worker pod, beside the coordinator's

**Decision**: a new pure module `micold-core/src/orchestrator/worker_pod.rs` with `step(record, seen, bounds) -> (record,
effects)`, driven by a new `micold-daemon/src/orchestrator/worker_pods.rs` through a `WorkerPorts` trait. The adapter that both
drivers need (insert a provisioned row, start it, remove it, read it, ask whether its daemon is linked) moves out of
`coordinator_hooks.rs` into a new `pod_ports.rs`, and both use it.

**Why**: `coordinator_pod::step` with `coordinator_pods::tick` and `PodPorts` is the same shape and is proven with a paused
clock and a fake port. Each tick compares the durable record with what is seen, so an orchestrator restart needs no extra path
(FR-021, FR-026).

**Rejected**:
- *Extend `coordinator_pod::PodRecord` with a role*. Its transitions differ in every state: a coordinator is replaced when it
  is lost, a worker never is (FR-034); a worker has clone, check, kept. One enum would make invalid states representable.
- *Keep the start in the tool call* (`start_flow.rs` as it is). A start takes minutes; FR-007 gives the call 10 seconds.

## R2. The start is recorded before the unit exists

**Decision**: accepting a start writes one `worker_pods` row (state `starting`) with the id that the unit will have. The `units`
row is inserted only when the session runs. Tools resolve `project / worktree` over the units first, then over the starting
rows; a starting one is refused with code `starting`, except `close_unit`, `delete_worktree` and `cancel_task`, which cancel
the start.

**Why**: today every unit row has a daemon and a session, and a task with no unit is what `queue::unclaim` puts back into TODO
(verified: `queue.rs` `unclaim`, `link_start`). The first stays. The second gains one exception, a task that a `starting` row
names. A direct `create_worktree` that fails "leaves no unit" (FR-009) for free.

Every path that meets a started task without a unit, or puts one back (verified):

| Path | With a `starting` row |
|---|---|
| `queue::boot`: links the live unit of the task's branch, else `unclaim` | leaves the task alone, before either; also when worker pods are switched off. Without this a restart during a start gives a task in TODO, a `capacity_free` for it, and a second row and pod |
| `unclaim` in `admit` and `link_start` | not reached: `admit` ends before the row exists, and `accept` replaces `link_start`. `accept` calls `unclaim` only when the insert was refused |
| `db/board.rs` `facts_in`, `board.rs` `ending` | no unit reads as a worker that runs: the item stays. Only `coordinator_removed` ends it: today as `failed`, with this feature as `cancelled` (a new rule), also for a claim whose row the removal's transaction did not see (plan Design 6) |
| `settle_exited`, the lost watch, `board_sessions`, `stop_units_on`, `untyped` | go by units, so they do not see it |
| `CoordinatorHooks::reconcile_on_start`, `finish_removal` | no row of a `removing` coordinator is `starting`: the removal's transaction moves every row to `releasing`, and the insert of a new one reads the coordinator's runtime row in its own transaction and is refused `removing` or `removed` (both under the place lock). The driver ends a `starting` row of such a coordinator all the same |
| the boot step for worker instances without a row (plan Design 5) | an instance that a row names is not one; the row names it before it is made |

**Rejected**: *a `UnitState::Starting`*. It would have to be excluded in supervision, board sessions, the briefing, the merge
gate and the message routing, and a failed start would have to delete a row that other tables point to.

## R3. The parent of a worker instance is the coordinator's stable name

**Decision**: `spec.parent.name` is `coordinator-<coordinator id>`: a name for people and for the CRD's rule, never looked up by
the listener. No change of the CRD's validation.

**Why**: the CRD demands a parent for a worker, and lets only `spec.suspended` change (verified:
`deploy/helm/micold/crds`, `x-kubernetes-validations`). A coordinator that recovers gets another instance, and one without a pod has
none, so an instance name would be wrong or missing. Helm does not upgrade files in `crds/`, so a loosened rule would not
reach existing installs.

**Rejected**: *make `parent` optional* (needs a CRD upgrade by hand on every install); *the coordinator's current instance
name* (stale after the first recovery, and nothing for a coordinator without a pod); *an owner reference* (Kubernetes would
delete the workers with the coordinator's instance, against FR-025).

## R4. When does a pod count as placed? No new status field

**Decision**: the orchestrator derives it from the status that exists. `TemplateFull`, `Unschedulable` and `QuotaExceeded` are
the *room reasons*. The enrol clock is held at zero while the last status carries a room reason and runs from the first status without
one. Four corrections in the listener make those reasons exact and early (`listener/executor.rs`, `reconcile.rs`):
1. a pod with `PodScheduled=False` is `Unschedulable` with the scheduler's message at once. Today `pod_state` turns
   `PodProgress::Stuck` into plain `Pending`, so the reason appears only when the Deployment's progress deadline passes, after
   10 minutes (verified);
2. a Deployment past that deadline is `Unschedulable` only when its pod has no node. Today `workload.stalled` says it always,
   which would turn a daemon that never becomes ready into a wait;
3. a pod the ReplicaSet could not create because of a quota (`ReplicaFailure` with "exceeded quota") is `QuotaExceeded`. Today
   only a refusal of the listener's own objects is;
4. a pod that is not scheduled because its claim is not bound is `StorageFailed`: a failure, not a wait.

**Why**: an added status field is dropped by the API server where the CRD was not upgraded (R3). The scheduler reports within
seconds, so the clock starts at most some seconds early, which is on the safe side of nobody's work: nothing has run yet.
After an orchestrator restart the clock starts at the restart, so downtime is not counted as a failed attempt (FR-026).

**Rejected**: *a `scheduledAt` status field*; *reading pods from the orchestrator* (it has no RBAC for pods in the `crd`
backend, by design of #2689).

## R5. Who waits how long

**Decision**: `StartRun` gains `room: RoomPolicy`. `Bounded(enrol)` for workers: after that time with a room reason the start ends
`NoRoom`, uncounted. `Forever` for coordinators: the wait is reported as `InstanceSeen::Waiting(reason)`, the coordinator stays
`starting` or `recovering` with that cause and spends no attempt. `WithinEnrol` for daemons an owner adds: as today, one clock
over all.

**Rejected**: *an uncounted failure and a new instance for a coordinator*: it would delete and make an instance every two
minutes, and lose its turn in the cluster's own queue.

## R6. The orchestrator admits, the listener enforces

**Decision**: a new pure module `micold-core/src/orchestrator/places.rs`. Taken places are the union, by instance name, of the
instances of the template in the cluster (also those being deleted) and of the records that want one (`worker_pods`, coordinator
runtime rows, provisioned rows). Admission and the insert of the `worker_pods` row happen under one lock and in one
transaction. The listener's own check of `maxInstances` stays as it is, as the backstop.

**Why**: the orchestrator runs as one replica (`Recreate`), so one lock is enough, and the durable row holds the place across a
restart. The union counts a row whose instance is not made yet and an instance whose row is gone.

A coordinator does not create its instance until the place book grants it a place, so the longest waiting one goes first
(FR-015). Today the listener lets in whichever it looks at first.

**Rejected**: *let the listener refuse* (`TemplateFull` arrives seconds after the call was answered; FR-012 wants a refusal);
*PriorityClass* (an object outside the namespace; the spec's Assumptions exclude it).

## R7. What is announced: a look at what can be started, and what each task was told

**Decision**: where worker pods are made, `capacity_free` no longer follows transitions. Every 10 seconds the existing capacity
watch looks which tasks are *tellable* and sends one event to each coordinator that has a tellable task it was not told of. The memory is one
durable column per task, `queue_tasks.told_at`.

```text
quiet        = now < room_backoff.quiet_until
startable(t) = its coordinator is running, start_check(t) admits it (its phase, the global cap, its edge, its blocks),
               places::judge admits a worker (a free place, no hold; when the template or cluster cannot be read, the look is skipped),
               and last_start(t) is not `failed`
look         : for a task in TODO that is not startable: told_at = null (quiet or not)
               unless quiet, for a coordinator with a startable task whose told_at is null, and no unacknowledged
               capacity_free: in one transaction, insert the event with all its startable tasks and set their told_at = now
tellable(t)  = startable(t) and not quiet
```

| What else is written | When | Where |
|---|---|---|
| `told_at` and `last_start` are cleared | `queue::claim` takes the task, or a start is refused `no_capacity` (phase, cap, place or hold) | with the claim; in the refusal path of `worker_calls::accept` |
| `last_start = failed` | a start ends after its last failed attempt or a final cause | in the transaction that moves the item to TODO |
| `last_start = no_room`; `quiet_until = now + 5, 10, 20, 40, 60 minutes`, next step, unless it is quiet already | a start ends because the cluster has no room | in the same transaction, before the place is given back |
| `last_start = no_room` alone | a start ends because of a hold: the hold itself keeps the look quiet, and its end is told at once (US3.8) | the same |
| the step goes back to 0; `quiet_until` stays | a worker pod is placed | with the driver's record |
| `quiet_until = null` | the row of a worker that has run (`running_since`) is deleted | in that transaction |

**The announcement code that exists** (verified). With worker pods on, only the look sends; no other site can.

| Site | With worker pods on |
|---|---|
| `queue::emit_capacity_free`, the one function that sends; called by `capacity_changed` and `board_tick` | returns at once: the look in the same watch replaces it |
| `messages.rs` `watch_worker_exits`: fingerprint of coordinators, selections, online daemons and `slot_free`; its first look counts as a transition | not computed. `slot_free` (load of the daemons that exist) says nothing about a pod that is not made yet. The rest of the watch stays |
| callers of `capacity_changed`: an ended unit, `delete_worktree`, a settled exit | still settle tasks and move the board; nothing is sent by them |
| `db/board.rs` `change`: raises `capacity_versions` for a slot that opens and for `StartFailed`; `projects.rs`: raises it for a changed limit | go on and are read by nobody |

With worker pods off all of it is as today, and the look does not run (FR-006).

**Why no start announces itself**: a task is told again only after its `told_at` was cleared. For its own start that is the claim, and
then the start ends in one of three ways: the worker runs; it failed, and the task is not startable until its coordinator starts it
again; it found no room, and nothing is tellable for at least 5 minutes, doubling, or while the hold stands. A refusal comes from the functions that the
look uses on the same state (a call with or without `fast_path` stores that label before it is judged, also when it is refused, and the
look reads it), so after a refusal the look says "not tellable" until somebody else gives room back. Pods that come and
go, daemons that come online and the place between two attempts are not looked at at all: the row holds the place. For another task a
failed start does open a place, and that task is told; its own start then ends in one of the same ways, so n broken tasks end after
n starts.

**Why no task is forgotten**: the look compares states, not changes. A limit raised while the orchestrator was down, a release
between two looks, a hold that ended or a crash at any point leaves a tellable task with `told_at` null, and the next look sends
it. A task that was told and is still startable needs no second event, also after a quiet time: the first is durable, and the
quiet time does not touch `told_at`. A boot does nothing special. An unacknowledged event only delays the next one, as today,
because nothing is marked as told.

**Rejected**:
- *a capacity version per change with an audience and a "judged at" per coordinator* (the first version of this plan): every source of a
  change has to be known and to bump exactly once, in its own transaction and across a restart; the review found four ways past it.
- *Telling a startable task again every 5 to 60 minutes until it is started*: not needed for a durable event, and it would wake a coordinator
  that leaves a task in TODO on purpose for ever. For a failed task it would make three pods an hour on a broken template.
- *A quiet time per task*: FR-014 wants other coordinators kept quiet too when the cluster is full.

## R8. The clone and the session reuse the paths that exist

**Decision**: after the daemon is online, `LinkDirectory::add_project_url` clones each repository (it answers before the clone
ends), the driver waits until the project is listed or its clone failed, at most 10 minutes, then calls `start_flow::start_unit` with
that daemon as the only candidate. The session is adopted when the daemon already lists one in that worktree (the orchestrator
was restarted between two steps), as `SessionAnswer::Occupied` does for a coordinator.

**Why**: FR-002 holds by construction, because the candidate list has one entry. Tokens and the git author are handed over by the
same directory, acting as the coordinator (#2816), so FR-005 has no second path.

A failed clone gains a reason (`refused`, `empty`, `broken_off`), because only the last one is worth another pod (FR-009). It is an
additive field; an older daemon's failure without one counts as `broken_off`.

**Rejected**: *clone in an init container* (needs the git token in the pod's spec); *a volume snapshot of the coordinator's
clone* (needs a CSI driver kind does not have).

## R9. What is unsaved, and how a pushed commit stays "saved"

**Decision**: a new daemon request `CheckUnsavedWork`, announced with the capability `unsaved-work/1`. For every repository of
the unit on that daemon it reads, with git only:
- files: `git status --porcelain=v2 -z --untracked-files=all` in the project root and in each worktree;
- stashes: `git stash list` once per repository;
- commits: reachable from any local branch or any worktree's HEAD, and not from `refs/remotes/*`, `refs/micold/saved/*` or
  one of the commit ids that the request names.

`refs/micold/saved/*` is a keeper: while a session is in a turn every 10 seconds, at each end of a turn and at each check the daemon
copies the tips of `refs/remotes/*` there, so that a later `git fetch --prune` does not make a pushed commit look unsaved. The
commit ids in the request are the pull request heads the orchestrator has seen (`pr_monitors`): they cover a squash merge.

Any error, a missing capability or no answer within 8 seconds is *could not be read*, never *nothing unsaved* (FR-018).

**Known limit**: a branch that is pushed, deleted on the remote and pruned within 10 seconds and has no pull request is reported as
unsaved. It errs towards keeping the pod.

**Rejected**: *compare with the default branch* (a squash merge has other commit ids); *a `pre-push` hook or
`core.hooksPath`* (it would replace the project's own hooks, and it runs before the push succeeded); *the reflog of the remote ref*
(git deletes it with the ref); *the orchestrator asks GitHub* (needs a commit list first, and is not there for other hosts).

`unit_ladder::check_cleanup` (no caller in the product) asks for more than this feature wants, for example a merged pull
request. It is removed with its `UnitSupervisor::cleanup` wrapper, so that there is one rule.

## R10. Who ends the session of a closed worker

**Decision**: the worker pod's driver. `board_sessions::stop_closed` skips units that have a `worker_pods` row. The driver reads
"closed" from the unit's state (`Done`) on every tick, so `messages.rs` and `merge_gate.rs` need no new call and a close
that a crash cut off is found again. `delete_worktree`, a discard and a removal write `over` into the row themselves, because
`stopped` alone is not over.

**Rejected**: *hooks in every place that closes a unit*: one missed place leaves a pod for ever.

## R11. The confirmations carry the list, not a token

**Decision**: `remove_coordinator` gains `accept_loss: [unit id]`. The orchestrator reads the unsaved work of all workers in
parallel (8 seconds each at most), and answers with the list, removing nothing, when a worker on it is not accepted. The client shows
the list and sends its unit ids back. `discard_worker_pod` works the same with a digest of what was shown. It is the pattern of
`stop_provisioned_daemon` (`confirm_sessions`, answered `confirmation_required`). Both are client requests for owners and
operators only; no agent tool can send them. A coordinator asks its user with the question tool that exists.

**Why**: "asked again when another worker belongs on the list" (FR-020) is a comparison of two sets, with nothing to store or
expire. An older client, which cannot show the list, is refused `unsaved_work` with a readable text; it is told apart by the missing
field, and nothing is removed.

**Rejected**: *a stored confirmation id with a time limit*; *the MCP confirmation host* (`mcp/confirm.rs`): it confirms a tool call
that an agent made, and the agent must not be able to begin the discard.

## R12. Lost or only unreachable

**Decision**: lost is a fact, never a timeout: the instance is gone, or the listener reports that its claim is gone or was
replaced. For a worker the listener does not make the workload again on an empty claim (it does for a coordinator, #2460 C7): it
deletes the workload and writes `Failed` with `IdentityMissing`. No new reason is added, because the enum is closed and an older
reader could not parse the status during an upgrade. Everything else, also a pod that `Failed` for another reason, is
unreachable after the relink bound and keeps its pod and volume.

**Rejected**: *`onUnlinked: replace` for workers* (it may delete the only copy, FR-034).

## R13. Ten places by default

**Decision**: `maxInstances` 4 to 10 in `deploy/helm/micold/values.yaml` and `DEFAULT_MAX_INSTANCES`, 2 to 4 in
`deploy/environments/local/micold.yaml`. The default in the CRD schema is generated from the constant and only matters for templates written by
hand. An operator's own number is untouched (Helm keeps set values).

## R14. How the tests stand

**Decision**: the listener is played in process. `tests/orchestrator/worker_pods.rs` runs a real orchestrator and, for every instance
that is created, starts a real daemon over a real socket with a fresh home (`PlayedListener` over `FakeInstances`). It can refuse,
hold back, kill, and empty a home. That is end to end by Principle I. Only what a cluster alone can show runs on kind: pods and claims
are really made and deleted, the worker limits, the scheduler's and the quota's refusal, the memory limit, and a rollout.

The kind steps get a shard of their own (`workers`), on their own release, so that #2873 and #2820 in the coordinator shard
neither hide nor cause a red result here.

**Rejected**: *more steps in `e2e-kind-coordinator.sh`*: its C7 is the flaky one, and a red step ends the script.

## R15. Order with the work that is open

| Work | What it touches | What this feature does |
|---|---|---|
| PR #2880 (#2816 M2) | `coordinator_calls.rs`, `link_start.rs`, `directory.rs`, protocol version, migration 0030 | not a blocker. New code goes into new files. Whichever merges second takes the other in, renumbers its migration and bumps the protocol version again. What #2880 adds to the start is kept, and its tests must stay green on worker pods. |
| Restructure of the project layout | moves code after #2880 and #2876 | M1 should merge before it starts or after it ends, not in between |
| #2873, #2820 | recovery of coordinators' pods | own shard (R14) |

No fact in this plan depends on an outside version that may have changed, so nothing was looked up on the web.
