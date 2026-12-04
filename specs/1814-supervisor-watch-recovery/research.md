# Research: supervisor watch loop and recovery (#1814)

## D1. Where the script/skill line falls
- **Decision**: the classifier, the ladder arithmetic, the row writer and the escalation text are bash
  in `supervisor-recover.sh`; the skill reads MCP state, calls the three effects and sets Notes.
- **Rationale**: same split as #1813 and #1815; FR-014 asks for a pure fixture-testable function.
- **Rejected**: ladder logic in skill prose (untestable, drifts); a long-running daemon-side policy
  (out of scope, spec).

## D2. Where the ladder lives
- **Decision**: derived from the *Interventions* rows (`| Run | When | What |`, Run = branch, When =
  epoch seconds, What = kind) plus the run's current `since`. A rung row counts only when its time is
  at or after the start of the current stall episode: `since` for `stuck`, `last_activity` for an idle
  `running` run. `restart` rows count over the run's life.
- **Rationale**: FR-010 and FR-011: a restarted supervisor continues the ladder; progress resets by
  a later `since` or activity, never by deleting rows (US6.3). No new column, no new section.
- **Rejected**: a `Rung` column on the runs table (shifts `col()` of every ledger, see #1815 D2); a
  sidecar file (second thing to lose, `check-owner` covers one file); counting rows since the last
  `none` (a `none` writes nothing, FR-009).

## D3. Dedup of `escalate` and recovery from it
- **Decision**: dedup is by row and episode: `escalate` is suppressed only when an `escalate` row
  exists at or after the stall episode start E (stall) or after the newest `restart` row (death). A
  later stall (new `since`) or a death after a further restart therefore escalates again. The skill
  also sets the run Note `escalated: <reason>` after reporting; `--escalated yes` on a live, healthy
  run prints `none recovered` and the skill clears the Note. The marker never suppresses an escalation.
- **Rationale**: US3 needs "once" per episode and "starts again when the run leaves the state"; a
  sticky flag would hide a second episode (review round 1).
- **Rejected**: a sticky flag as dedup; an `Escalated` ledger field (column shift, see #1815 D2).

## D4. Writing the row before or after the effect
- **Decision**: row first, then the call; a failed call leaves the row and a Note
  (`ledger set <n> Note "<error>"`).
- **Rationale**: spec Edge Cases: a failing call counts as an action taken, so it is not repeated on
  every wake; a crash between the two cannot repeat a restart. Same write-first rule as *Start an
  issue* step 3.
- **Rejected**: row after the call (a crash or a failed write repeats a restart; an interrupted
  session gets two nudges).

## D5. Stopped and dead
- **Decision**: a session is dead when its `ref` is absent from a readable, non-empty list, or its
  `lifecycle` is `idle`, `failed` or `interrupted_resumable`, or its `activity` is `ended`, or either
  field is the literal `stopped`. `starting` and `restarting` are live and never acted on.
- **Rationale**: `lifecycle_name` and `activity_name` in `crates/micold-daemon/src/mcp/tools.rs`
  have no `stopped` value; the spec's "stopped" maps to a session with no running process.
- **Rejected**: treating only absence as death (a failed session would wait for a human, the case
  the issue names).

## D6. Fields main does not report
- **Decision**: `last_activity` (epoch seconds) and `context_tokens` are read when present; absent,
  idle stall and `clear-resume` never fire (spec Edge Cases, Assumptions). `stuck` and death work
  today. No daemon change here.
- **Rationale**: `session_row` carries `ref`, `label`, `ai_cli`, `lifecycle`, `activity`, `worktree`,
  `is_caller` and optional `parent`, `parent_state`, `origin`. A daemon change is a Rust feature of
  its own and would pull Principles I and V into a tooling change.
- **Rejected**: reading `context.py` for another worktree (same-worktree only); parsing a transcript
  (forbidden by the spec).

## D7. Limit names
- **Decision**: `AUTOPILOT_SUP_DWELL` (seconds, 1800: the idle limit and the gap between rungs),
  `AUTOPILOT_SUP_RESTART_CAP` (2), `AUTOPILOT_SUP_CONTEXT_CAP` (150000). Invalid values exit 2.
- **Rationale**: the `AUTOPILOT_SUP_` prefix is the supervisor's (`AUTOPILOT_SUP_MEM_MIB`). Not
  `AUTOPILOT_CONTEXT_CAP`: `context.py` already reads it, and the supervisor sets it to 80000 for
  its own context, a different quantity.
- **Rejected**: one name for both caps (the collision above).

## D8. Dead and `asking`, and routing rows
- **Decision**: precedence is `done`, foreign, `dead-no-ledger`, unreadable list, `blocked`, dead,
  `asking`, over cap, stalled. A dead session of an `asking` run is restarted; the skill then runs
  `supervisor.sh route drop <issue>`, and the resumed worker asks again from its ledger, which
  `route add` re-collects under the new session id.
- **Rationale**: an answer composed for the dead session id would go nowhere (`route compose` keys
  the session by the Routing row). Resume rebuilds the open escalation from the ledger.
- **Rejected**: leaving a dead `asking` run to the person (the issue's first "done when" is a dead
  session resuming); patching the Session cell of Routing rows (a second writer for a rare case).

## D9. Resume prompt and the relay line
- **Decision**: the prompt of a restart is exactly `/speckit-autopilot resume` (FR-003). A task of M3
  checks `rules/supervised.md` covers the relay (a worker reaches only its parent and siblings); if
  it does not, a second line carries the relay sentence of *Ownership* and the first line stays
  exact.
- **Rationale**: resume finds the ledger by branch (`rules/resume.md`) and reads `Supervised: yes`.
- **Rejected**: appending `supervised` (the worker's ledger already says so).

## D10. Clock
- **Decision**: every age is `max(0, now - t)`; `now` is `--now` (fixtures) or `date +%s`; the
  run-status reading's own `seconds_in_state` is not used, so the classifier has one clock.
- **Rationale**: spec Edge Cases, clock skew; one source keeps the table tests exact.
