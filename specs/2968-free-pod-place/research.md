# Research: free the pod place (#2968)

Base: `specs/2956-hold-and-run-first/m2-draft.md` (reviewed design of the hold part).

## R1. A column beside the state

**Decision**: `worker_pods.pod` = `present | suspending | away | resuming`, as `resize` already sits beside `state`.
**Rejected**: m2-draft's three `WorkerState`s: a finished and a parked worker without a pod need their `state` (`Kept`, `Running`) for
what happens next, so each new state would need a "came from" field; every `match` on `WorkerState` would grow.

## R2. Suspend through the provisioner

**Decision**: `supervisor.stop` and `supervisor.start`. `stop` sets `Desired::Stopped` and calls `set_suspended(true)`; `start` unsuspends
in `ensure` and expects the link. `Failed -> Stopping` becomes legal.
**Rejected**: `set_suspended` directly, as the resize does: the row stays `Desired::Running`, so it stays a claim, restore keeps treating it
as running and #3064 cannot tell it is not wanted; a second waiting loop for come-backs; a retention policy `keep` with a new instance
(new identity and secrets).

## R3. The listener's limit

**Fact**: `Phase::Suspended` counts, and a scale from 0 is not checked. **Decision**: the status gains `podLeft` (any pod not ended, terminating
included); a worker instance that is `Suspended` with `podLeft: false` does not count; a worker's scale from 0 is checked. Coordinators and owners keep today's rules. The resize's short suspend is
covered: the `Book` counts its row, so no other worker is made meanwhile.
**Rejected**: "no `pod_name`" (the listener leaves a terminating pod out of it, so a place would free while the pod still runs);
delaying the `Suspended` report (the resize already reads `pod_name`); a new spec field.

## R4. Giving up a come-back without deleting

**Decision**: `CrdProvisioner` deletes a worker's instance only when its daemon certainly never enrolled; else it suspends. Stateless,
so restart-proof. **Rejected**: "delete unless enrolled" (a revoked daemon and an unreadable store would answer "not enrolled", and the
volume would go).
**Rejected**: m2-draft's `GiveUp` flag in `StartRun`: a restore after a restart would not know it, and a lost flag deletes the volume.

## R5. Places and order

**Decision**: the `Book` has no claim for an `away` row and holds back one place per row with `wanted_since` from every start that is not a
first task's (FR-007). The board's come-backs keep the order of #2956 and set `wanted_since` only when the place is all they lack; a
**Start session** is ordered only against other **Start session** wishes, or it and an older return would wait for each other. `room.rs` adds the pod to what an item needs. A **Start
session** is not on the board: it goes before the board's returns, behind first tasks, the longest waiting first.
**Rejected**: a queue table for come-backs (the order is `wanted_since`); no reservation (a coordinator's `create_worktree` would pass a
waiting come-back); **Start session** as an ask inside the board's walk (returns are grouped by project and phase and ordered by the
coordinators' queues, where it has no position).

## R6. What a finished worker received

**Decision**: stored labels (`received`). Rows from before the upgrade get the project's repositories at boot. Such a list misses a
repository removed from the project since the clone; its clone is still checked, because every clone the daemon holds is
(`check_unsaved_work_of`). Accepted: one that was both removed and is gone from the daemon reads as nothing, as today.
**Rejected**: asking the daemon what it holds (a repository that is gone from it would count as nothing unsaved); leaving old rows unknown
(every worker running at the upgrade would be kept for ever).

## R7. Upgrade

**Decision**: the migration sets `pod = present`; the due rules then apply to existing rows, with no one-off code but R6's.
A `Kept` row is given back at its first look (M1), a held or parked one at its first tick (M2).

## R8. The certificate

**Decision**: #3064's re-enrolment; no link check is relaxed (m2-draft's R15 stays rejected).
