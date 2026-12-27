# Research: monitor an unreported pull request

## R1. Where the turn end is seen

**Decision**: in `UnitSupervisor::spell`, just before it stores the idle notice.
**Why**: every condition of an unfinished turn end is checked there already (30 s quiet, nothing sent, no question, no prompt, no agent, not cut off, not parked, the task needs its worker), so the lookup and the notice cannot disagree.
**Rejected**: the PR poller's cycle, which sleeps while no monitor is open and knows no turns; a hook in the daemon, which has neither the board nor the token.

## R2. How a lookup runs without delaying others

**Decision**: a `spawn_blocking` job; the supervisor's row holds its state, and `observe` returns at once.
**Why**: `observe` runs on the task that reads a daemon's messages (`fleet/watch.rs`), so 20 s of waiting there would hold up every worker of that daemon.
**Rejected**: asking inside `observe`; one queue for all lookups, where a slow repository delays the others.

## R3. The time limits

**Decision**: 20 s per request, all repositories at once; the notice goes out when the lookup is older than 25 s.
**Why**: held sessions are observed every 5 s (`UNIT_WATCH_EVERY`), so 25 + 5 keeps the notice within the 30 s of FR-009. An answer that comes after the notice is dropped by the step function.
**Rejected**: a limit of 30 s, which with the 5 s between looks breaks FR-009.

## R4. How "only monitored" is kept

**Decision**: a column on the link between monitor and unit, and the board's facts leave marked links out.
**Why**: it has to survive a restart and belongs to the pair of pull request and worker. With the filter, no board or merge rule changes, so FR-003 holds by construction.
**Rejected**: a monitor without a link, which needs no column: `get_pr` would not name the worker, and the user asked for the pull request to be attached to the task. "Linked, but the task has no `reported_at`": a returned task has none either, and one with an old report would move by an unreported pull request. A flag in memory: lost at a restart.

## R5. Attach as a report, or monitor only

**Decision**: monitor only, and remind the worker. Decided by the user on 2026-12-27: "Never move the task or merge without report_pr."
**Consequence**: the slot is free only once the worker reports. The reminder makes that soon in the usual case.
**Rejected**: counting the pull request as reported (the first version of this design): it could merge in a project without approval, and it stops a worker that is not finished.

## R6. What bounds the reminders

**Decision**: one runtime event per unit and pull request, by its request id; a message under it is looked for before one is sent.
**Why**: the messages are kept, so the bound holds over turn ends and restarts without new state. A worker that ignores the reminder ends its next turn with nothing new sent to it, so the idle notice goes to the coordinator as today.
**Rejected**: once per head. A worker that pushes in every turn and never reports would be woken at every turn end, and each reminder would hold back the idle notice, so the coordinator would never hear of it. Once per turn end: the same, without a push.

## R7. The branch

**Decision**: `UnitRecord::worktree`.
**Why**: a started task's unit stores its branch there; `board_sessions.rs` and `merge_gate.rs` compare it with branch names. In the incident it was `task-a9589af7`, the head of PR #2887.
**Rejected**: asking the daemon for the checked-out branch: one more call, and the spec leaves other branches out.

## R8. The check when the answer is there

**Decision**: read the board again and ask the step function once, before linking and reminding. The few statements after it are not one transaction with it.
**Why**: the worst results of the gap are harmless: a link beside a report at the same time leaves the report's mark (`monitor_only` never changes a link, `register` clears the mark), and a reminder to a worker that starts to work in that moment is read later. At the 25 s limit the reminder and the idle notice may both go out.
**Rejected**: one transaction over the monitor, message and board stores for a gap of milliseconds that `report_pr` has too.

## R9. Where the lookup's course is decided

**Decision**: a step function in `micold-core`; the supervisor keeps the state, the use case does the input and output.
**Why**: Principle IX, rule 3, and the limits and races are tested without a clock, a store or a thread.
**Rejected**: transitions written into the supervisor's row, which can be tested only through the whole supervisor.

## R10. Several repositories, one of them with a draft

**Decision**: each pull request is handled by itself: the ready one is reminded of, the draft is not.
**Why**: nothing moves by itself any more, so a wrong guess costs one message, and the reminder says to report when the work is finished.
**Rejected**: no reminder while one is a draft: one more rule, and a task whose draft is forgotten would never be reminded.
