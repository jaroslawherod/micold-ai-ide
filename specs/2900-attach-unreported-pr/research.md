# Research: attach an unreported pull request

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
**Why**: held sessions are observed every 5 s (`UNIT_WATCH_EVERY`), so 25 + 5 keeps the notice within the 30 s of FR-007. An answer that comes after the notice is dropped by the step function. The read of GitHub that a returned task's report needs (up to 30 s) happens before `Attach`, so it is inside the 25 s; after `Attach` only the store is written.
**Rejected**: a limit of 30 s, which with the 5 s between looks breaks FR-007.

## R4. How "only monitored" is kept

**Decision**: a column on the link between monitor and unit, and the board's facts leave marked links out.
**Why**: it has to survive a restart and belongs to the pair of pull request and worker. With the filter, no board rule changes.
**Rejected**: "linked, but the task has no `reported_at`": a returned task has no `reported_at` either, and must not be looked up, and one with an old report would move to CI by a draft. The monitor's `draft` field: a draft that is made ready would count as reported. A flag in memory: lost at a restart.

## R5. How attaching equals a report

**Decision**: one use case, `report_pull_requests`, made from `reported_fresh`, for `report_pr`, `report_done` and the lookup.
**Why**: FR-002 asks for the same outcome; shared code gives it, with the fresh read for a returned task.
**Rejected**: moving the task to CI directly; calling the tool as the worker, which needs its session's identity.

## R6. The check at the moment of attaching

**Decision**: read the board again and ask the step function, once before linking and once before counting the report. The few statements between a check and its write are not one transaction.
**Why**: `report_pr` has the same gap between `worker_may_act` and its write. A report at the same time is harmless: the unique index allows one open monitor, and a second report of a task in CI only waits for the next read.
**Rejected**: one transaction over the monitor and the board stores: a change of both for a gap of milliseconds that exists today.

## R7. The branch

**Decision**: `UnitRecord::worktree`.
**Why**: a started task's unit stores its branch there; `board_sessions.rs` and `merge_gate.rs` compare it with branch names. In the incident it was `task-a9589af7`, the head of PR #2887.
**Rejected**: asking the daemon for the checked-out branch: one more call, and the spec leaves other branches out.

## R8. A report that fails after the pull request was linked

**Decision**: link with the mark first, and clear it only just before the board counts the report. When the board refuses or fails, set it again.
**Why**: an unmarked open link counts as a report, so the task would never be looked up again, and here no worker sees the error and retries. A pull request that stays only monitored is found and attached at the next unfinished turn end.
**Accepted**: a crash between clearing the mark and the board's write, two local writes in a row, leaves the task as a crash inside `report_pr` does today.
**Rejected**: registering first, as `report_pr` does: the gap then holds a GitHub read of up to 30 s; a wider `awaits_report` that also looks at `reported_at`: a returned task has none either (R4).

## R9. Where the lookup's course is decided

**Decision**: a step function in `micold-core`; the supervisor keeps the state, the use case does the input and output.
**Why**: Principle IX, rule 3, and the limits and races are tested without a clock, a store or a thread.
**Rejected**: transitions written into the supervisor's row, which can be tested only through the whole supervisor.
