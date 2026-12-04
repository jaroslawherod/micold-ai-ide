# Feature Specification: Autopilot supervisor M3: watch loop with automatic recovery of dead and stuck sessions

**Feature Branch**: `claude/project-thread-xmjcg1`

**Created**: 2026-12-04

**Status**: Closed 2026-12-04 — shipped in PRs #2149, #2151, #2154

**Input**: User description: "autopilot supervisor M3: watch loop with automatic recovery of dead and stuck sessions (issue #1814)"

## Background

Builds on #1812 (`run-status.sh --json`: states `dead-no-ledger`, `done`, `blocked`, `asking`, `stuck`,
`waiting-ci`, `running`), #1813 (`autopilot-supervisor` skill, supervisor ledger `.autopilot/supervisor.md`,
`supervisor-watch.sh`), #1815 (question routing), #1816 (verify and report; its *Interventions* table
`| Run | When | What |` in the supervisor ledger) and #1857/#1858/#1860 (worktree `parent`, scope and
relay). Today the supervisor's *Report* only tells the person that a run is `stuck` or `lost`
("Never unblock or restart a `stuck`, `blocked` or `lost` run yourself") and the *Watcher* wakes it
only on a change of run-status state. A killed session, a session that stopped making progress, or a
session whose context has grown too large to be worth continuing all wait for a human.

This feature adds the recovery step to the watch loop: on each wake the supervisor classifies every
run it owns and, for a dead, stalled or over-cap session, acts on it with a bounded ladder, records
each action, and escalates to the person when the ladder is spent. Healthy runs are never touched.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A killed session resumes on its own (Priority: P1)

A supervised session is dead or stopped (its process was killed, the machine rebooted, the session
list no longer shows it or shows it stopped) while its run's ledger is not `done`. The supervisor
starts a new session in the same worktree and sends it `/speckit-autopilot resume`. The run carries
on from its own ledger; nothing of its work or PR is touched.

**Why this priority**: the first "done when" of the issue and the reason the loop exists: an
unattended queue must survive a killed session.

**Independent Test**: fixture run-status JSON (`running`, ledger phase `milestones`) with a session
list that lacks the run's session id (or lists it `stopped`); assert the classification is
`restart` and one intervention row is written, and that with the cap at 2 the third death of the same
run (two `restart` rows already, whatever progress lay between them) yields `escalate`, not a third restart.

**Acceptance Scenarios**:

1. **Given** a `running` row whose session id is absent from the session list and whose run is not
   `done`, **When** the watcher wakes the supervisor, **Then** it creates a session in that run's
   worktree with the prompt `/speckit-autopilot resume` and records the new session id and an
   *Interventions* row `restart`.
2. **Given** a session listed as `stopped` for a run that is not `done`, **When** the supervisor
   classifies it, **Then** the result is the same as for an absent session.
3. **Given** a run that is `done` (ledger phase `done`, PR merged), **When** its session has ended,
   **Then** nothing is restarted: a finished session is not dead.
4. **Given** a run already restarted the cap number of times (counted over its whole life, progress
   between deaths notwithstanding) that is dead again, **When** the supervisor
   classifies it, **Then** it does not restart it a further time: it escalates the run as
   non-convergence (User Story 3).

---

### User Story 2 - A stalled session is nudged, then interrupted and resumed (Priority: P1)

A live session makes no progress: its run-status state is `stuck` (open PR past its dwell limit), or
its session has been idle past the dwell limit with no open question (not `asking`, not `blocked`).
The supervisor first nudges it with a short input, and records that. If the run is still stalled one
dwell limit later, it interrupts the session and sends `/speckit-autopilot resume`. If it is still
stalled after that, it escalates (User Story 3).

**Why this priority**: the second "done when" of the issue.

**Independent Test**: fixture run-status JSON `stuck` (and a separate idle-session fixture) with the
intervention history of the run; assert `nudge` for no history, `interrupt-resume` after a nudge one
limit old, `escalate` after both, and `none` while a nudge is younger than one limit.

**Acceptance Scenarios**:

1. **Given** a live run past its dwell limit with no earlier intervention, **When** the supervisor
   classifies it, **Then** it sends the session a nudge (`send_session_input`) and records `nudge`.
2. **Given** that nudge is one dwell limit old and the run is still stalled, **When** classified
   again, **Then** it interrupts the session (`interrupt_session`), sends `/speckit-autopilot resume`
   to it, and records `interrupt-resume`.
3. **Given** the nudge is younger than one dwell limit, **When** classified, **Then** nothing is
   done (`none`): the session is given time to react.
4. **Given** a run whose state changed to anything but `stuck` or idle after a nudge (it progressed),
   **When** classified, **Then** the ladder for that run resets to the start and no further action is
   taken.

---

### User Story 3 - Non-convergence reaches the person once (Priority: P1)

When the ladder is spent (restarts used up, or a stall survived the nudge and the interrupt-resume),
the supervisor stops acting on the run, sets its row so no further action is taken, and tells the
person once, with the intervention history as evidence. It never loops.

**Why this priority**: bounds the cost and the harm of automatic recovery.

**Independent Test**: fixture ledgers with a spent ladder; assert `escalate` once, `none` on the next
classification of the same run, and the escalation text lists each intervention.

**Acceptance Scenarios**:

1. **Given** a run with its nudge and its interrupt-resume recorded and still stalled, **When**
   classified, **Then** the result is `escalate`, and once its `escalate` row is recorded the next wake
   classifies it `none` (the row is the dedup; the run's Note only marks it as escalated).
2. **Given** an escalated run, **When** the run later leaves its stalled state by itself (or the
   person fixes it), **Then** the supervisor resumes treating it as a normal run and its ladder
   starts again.

---

### User Story 4 - A session over the context cap is cleared, then resumed (Priority: P2)

A supervised session whose context is over the cap is expensive to continue and degrades. The
supervisor does not restart it (a restart would reload the whole context); it sends `/clear` and then
`/speckit-autopilot resume` so the run continues from its ledger in a small context.

**Why this priority**: cost; the run is correct without it. Required by #1857's recovery case.

**Independent Test**: fixture session metadata reporting a context size over the cap for a live,
healthy run; assert `clear-resume`, never `restart`, and that a run under the cap is `none`.

**Acceptance Scenarios**:

1. **Given** a live run whose reported context size is over the cap, **When** classified, **Then**
   the result is `clear-resume`: `/clear` then `/speckit-autopilot resume`, in that order, to that
   session, recorded as one intervention.
2. **Given** a run that is both over the cap and stalled, **When** classified, **Then** `clear-resume`
   is chosen, and it counts as that run's interrupt-and-resume rung in the stall ladder. A run over the
   cap but not stalled gets `clear-resume` too, and it advances no rung (the stall ladder is untouched).
3. **Given** no context size is available for a session, **When** classified, **Then** the run is
   never treated as over the cap.
4. **Given** a run over the cap, not stalled, already `clear-resume`d at the same `since` value (the
   call may have failed), **When** classified again, **Then** the result is `none`; a changed `since`
   makes it eligible again.

---

### User Story 5 - Healthy runs and foreign runs are left alone (Priority: P1)

A healthy run (live, progressing, within its dwell limits, under the context cap) gets no input at
all. A run in `asking` is handed to question routing (#1815), and one in `blocked` is reported. A
red CI or a conflict in a run's PR is the session's own business. Only the supervisor's own
children are ever touched.

**Why this priority**: the third "done when" and the ownership rule: a recovery loop that disturbs a
healthy session or another supervisor's run is worse than none.

**Independent Test**: a fixture run with one healthy, one `asking`, one `blocked`, one red-CI and one
foreign-parent run; assert `none` for each, and zero sends.

**Acceptance Scenarios**:

1. **Given** a healthy `running` or `waiting-ci` run, **When** the watcher wakes, **Then** the
   supervisor takes no action and writes no intervention row.
2. **Given** a run in `asking`, **When** classified, **Then** the result is `route` (hand to
   *Route questions*), not a nudge: a session waiting on a human is not stalled.
3. **Given** a run in `blocked`, **When** classified, **Then** the result is `report` (existing
   *Report* behaviour); it is never restarted.
4. **Given** a run whose PR has red CI or conflicts but whose session is live and not stuck,
   **When** classified, **Then** the result is `none`.
5. **Given** a run whose worktree `parent` is another worktree, none, or a `removed` one, **When**
   the supervisor builds its list, **Then** the run is not classified at all; a `removed`-parent run is
   reported, never adopted.

---

### User Story 6 - Every intervention is on the record (Priority: P2)

Each action the supervisor takes on a run is one row of the supervisor ledger's *Interventions*
table, so interventions per issue can be counted (#1803, and the report of #1816). The ladder
position of a run is read from those rows, so a restarted supervisor continues the ladder rather than
starting it again.

**Why this priority**: measurability and restart-safety; the actions are correct without it.

**Independent Test**: run the classifier, apply a fixture action, and read the rows back; assert one
row per action with run, time and kind, and that a second classification continues the ladder.

**Acceptance Scenarios**:

1. **Given** any recovery action, **When** it is done, **Then** an *Interventions* row
   `| <branch> | <epoch seconds> | <kind> |` is written before the next wake, with kind one of
   `restart`, `nudge`, `interrupt-resume`, `clear-resume`, `escalate`.
2. **Given** a supervisor restart with rows already present, **When** it classifies a run, **Then**
   the ladder continues from those rows.
3. **Given** a run that was nudged and then progressed, **When** its rows are counted, **Then** the
   rows stay (history), and the ladder is reset by progress, not by deleting rows.

---

### Edge Cases

- **Empty input.** No runs `starting` or `running`: the loop takes no action and the watcher is not
  started. An unreadable or empty session list is never read as "every session dead": no restart
  happens on a failed read (the classifier prints `none sessions-unreadable` and the wake takes no action).
- **Failure.** A `create_session`, `send_session_input` or `interrupt_session` that fails is
  recorded in the run's row of the supervisor ledger runs table (`supervisor.sh ledger set <n> Note "<error>"`; the *Interventions* table has no Note column) and its *Interventions* row is written even though the call failed, so the ladder counts it as an action taken (a failing call is not repeated on each
  wake, including a failed `clear-resume`, which is not retried for the same `since`). The Note is a single cell that a later failure overwrites, so the *Interventions* rows are the history; the next wake takes the next rung or escalates. A `not_found` on a send means the session is
  gone: the skill blanks the row's Session cell, which the classifier reads as dead on the next wake.
- **Concurrency (Principle II).** Two runs stalled at the same wake are handled one at a time in
  ascending issue order, each intervention written before the next is started. A run that went
  `done` between the read and the act is re-read before the action and left alone. Two supervisors
  never act on one run: the ledger *Owner* and the worktree `parent` rule of #1857 decide.
- **Race with the session itself.** A run that resumes by itself between classification and the
  action is re-read once more immediately before it; if no longer stalled, the action is skipped.
- **Clock.** Dwell is computed from recorded epoch seconds and the clock of the run-status reading
  (`AUTOPILOT_NOW` in fixtures); a wake that skews backwards never produces a negative age.
- **Browser differences (Principle VI).** None: the feature is scripts and a skill, no UI.
- **Session metadata missing a field.** A session list without a last-activity time, without a
  context size or without a parent field never produces `nudge`, `clear-resume` or an action on a
  foreign run respectively; only the actions whose data is present are possible.
- **Done during recovery.** A restart of a run whose ledger says `done` is refused.

## Clarifications

### Session 2026-12-04

- Q: Is one idle limit enough, given a healthy `waiting-ci` run? → A: idle-stall detection applies to `running` only; `waiting-ci` is stalled only when run-status reports `stuck` (PR-state limits of #1806). _(agent-resolved: review round 1 F5, `rules/waiting.md` *PR states and dwell limits*)_
- Q: Where does the supervisor read a session's context size on main? → A: only from a context-size field of the session row if the daemon reports one; main's `session_row` reports none today, so `clear-resume` is dormant until it does, and no transcript is read. _(agent-resolved: `crates/micold-daemon/src/mcp/tools.rs` `session_row`, FR-007, Edge Cases *Session metadata missing a field*)_
- Q: Are 2 restarts and a 30-minute idle limit the right defaults? → A: yes, as overridable defaults; 30 minutes matches the dwell limits of `rules/waiting.md`, and 2 restarts bounds a flapping run cheaply, with every action visible in *Interventions*. _(agent-resolved: `.claude/skills/speckit-autopilot/rules/waiting.md#PR states and dwell limits`)_

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The supervisor MUST classify every run it owns (worktree `parent` equal to its own
  ref, `starting` or `running` row) on each watcher wake, from that run's `run-status.sh --json` and
  the session metadata of `list_sessions` (never a transcript), into exactly one of `none`,
  `restart`, `nudge`, `interrupt-resume`, `clear-resume`, `escalate`, `route`, `report`.
- **FR-001a**: Recovery MUST replace *Restart* step 4 (Liveness: dead `running` row becomes `lost`) and
  the sentence "Never unblock or restart a `stuck`, `blocked` or `lost` run yourself" of *Report* in
  `.claude/skills/autopilot-supervisor/SKILL.md`: a dead session is classified before any `lost`
  mapping and restarted per FR-002/FR-003. `lost` stays only for run-status exit 2 or 3, and a
  `dead-no-ledger` run past Grace; an escalated run keeps its row state and its Note; a `dead-no-ledger` run within Grace is
  `none`. `blocked` is still never restarted.
- **FR-002**: A run whose session id is absent from the session list, or listed stopped, while its
  run-status state is not `done`, MUST be classified `restart`. An empty or unreadable session list
  MUST NOT classify any run `restart`.
- **FR-003**: `restart` MUST create a session in the run's existing worktree with the prompt
  `/speckit-autopilot resume`, store the new id in the row's Session cell, and leave the run's
  branch, ledger and PRs alone. It MUST be refused for a `done` run.
- **FR-004**: A live run whose run-status state is `stuck`, or whose session has been idle longer
  than the idle limit while its state is `running` (never `waiting-ci`, `asking`, `blocked`, `done`:
  a run waiting on CI is stalled only when run-status says `stuck`), MUST be classified
  as stalled. A stalled run MUST first be nudged (`nudge`: one `send_session_input` with a short
  fixed text), and MUST NOT be nudged again while one dwell limit has not passed since the nudge.
- **FR-005**: A run still stalled one dwell limit after its nudge MUST be classified
  `interrupt-resume`: `interrupt_session`, then `/speckit-autopilot resume` to the same session.
- **FR-006**: A run still stalled one dwell limit after its `interrupt-resume`, or dead again after
  the restart cap, MUST be classified `escalate` exactly once: reported to the person as
  non-convergence with its intervention rows as evidence, with no further automatic action until the
  run leaves the stalled or dead state.
- **FR-007**: A live run over the context cap MUST be classified `clear-resume` (`/clear`, then
  `/speckit-autopilot resume`, to that session), never `restart`. It MUST count as the run's
  `interrupt-resume` rung only when the run was also stalled; for an over-cap run that is not stalled
  it advances no rung. To avoid a loop, a run is `clear-resume`d at most once per `since` value. A session with no context size reported is never over the cap.
- **FR-008**: A run in `asking` MUST be classified `route` and a run in `blocked` `report`; neither
  is ever nudged, interrupted or restarted. A run whose open PR has red CI or conflicts, but whose
  state is not `stuck` and whose session is live and not idle past the limit, MUST be classified
  `none`.
- **FR-009**: A healthy run (live, not stalled, under the cap, not asking, not blocked) MUST be
  classified `none` and MUST receive no input, interrupt or restart and no *Interventions* row.
- **FR-010**: Every action of FR-003 to FR-007 MUST be written as one row of the supervisor ledger's
  *Interventions* table (`| <branch> | <epoch seconds> | <kind> |`, kind one of `restart`, `nudge`,
  `interrupt-resume`, `clear-resume`, `escalate`) before the next action on any run. The ladder
  position of a run MUST be derived from those rows and the run's current state, so a restarted
  supervisor continues it.
- **FR-011**: Progress (a run-status state other than stalled, or a changed `since` timestamp) MUST
  reset only the run's stall rungs (nudge, interrupt-resume); the rows stay as history. Restarts are
  counted over the run's whole life (all its `restart` rows) and are never reset, so the (cap+1)-th
  death escalates.
- **FR-012**: The loop MUST be event driven: it waits through `supervisor-watch.sh` (one background
  wait, no polling, no repeated `gh pr checks`). `supervisor-watch.sh` stays unchanged (it prints only `CHANGED` or `CEILING`);
  the supervisor MUST run the classification on every wake, `CEILING` included, so a death or an idle
  past the limit is acted on within one watcher ceiling even when run-status state did not change.
- **FR-013**: The supervisor MUST act only on runs of which it is the parent (`runs-of-parent.sh
  --check`) and MUST NOT take over a run's PR or work (`rules/ownership.md`). A run of another parent,
  none, or a `removed` one is not classified; a `removed` one is reported.
- **FR-014**: The classification MUST be a pure, fixture-testable function (inputs: run-status JSON,
  session metadata, intervention rows, the clock, the limits; output: the action and a reason); the
  effects (`create_session`, `send_session_input`, `interrupt_session`) stay in the skill.
- **FR-015**: The limits MUST be configurable: the dwell limit, the restart cap, and the context cap,
  each by an environment variable with a documented default, and each printed in the escalation so the
  person sees what was exceeded.
- **FR-016**: Before each effect the supervisor MUST re-read the run's state once and skip the action
  if the run is no longer in the state that triggered it.

### Key Entities

- **Run**: one supervised issue: a worktree, a session, a run ledger, its state from `run-status.sh`.
- **Session metadata**: per session from `list_sessions`: id, status (live, stopped), last-activity
  time, context size where reported, parent where reported.
- **Intervention**: one row `| <branch> | <epoch seconds> | <kind> |` in the supervisor ledger.
- **Ladder position**: derived from a run's interventions since its last progress: none,
  nudged, interrupted-or-cleared, restarts used, escalated.
- **Limits**: dwell limit, restart cap, context cap.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A killed session's run is running again in a new session within one watcher ceiling
  (10 minutes by default) with no human action, in the fixture run.
- **SC-002**: A session idle past its dwell limit receives exactly one nudge, then exactly one
  interrupt-and-resume, then exactly one escalation; the fixture counts 1, 1, 1.
- **SC-003**: Over a fixture run of N healthy sessions across many wakes, the number of inputs,
  interrupts and restarts sent is 0.
- **SC-004**: Every intervention appears as one ledger row: rows equal actions in every fixture, and
  interventions per issue can be read with one `grep`/table read.
- **SC-005**: No run of another parent, none or a `removed` parent receives any action in any
  fixture (0 of N).
- **SC-006**: A session over the context cap is never restarted with its context: 0 restarts, 1
  `clear-resume` in the fixture.

## Assumptions

- The session list reports, per session, an id and a status; it MAY report a last-activity time, a
  context size and a parent. Where a field is absent the action that needs it is not taken (Edge
  Cases). On main today a `list_sessions`/`get_session` row (`session_row`) carries only `ref`,
  `label`, `ai_cli`, `lifecycle`, `activity`, `worktree`, `is_caller` and the optional parent and
  origin fields: no context size and no last-activity time. The supervisor reads the context size
  from the row only when a field for it is present; it never reads another worktree's transcript
  (`context.py` is same-worktree only). Until the daemon reports it, `clear-resume` and idle-based
  stall detection are dormant and only `stuck` run-status stalls and dead sessions are acted on.
- The idle limit for a `running` session defaults to 30 minutes; a `stuck` run uses the PR-state limit
  of #1806 already inside `run-status.sh`; `waiting-ci` is excluded from idle detection (see Clarifications).
- The restart cap is 2 restarts per run before escalation, and the context cap defaults to 150000
  tokens, the cap of `rules/context.md`. Both defaults, and the 30-minute idle limit, are overridable by environment variable (names fixed in the plan).
- A resume is `/speckit-autopilot resume`, as the issue states; `rules/resume.md` finds the run's
  ledger by its worktree branch, so the new session needs no further argument.
- `run-status.sh` is read-only and its states are as in #1812; this feature does not change them.

## Out of scope

- Answering a session's questions (#1815) and the final verify and report (#1816): only handed to.
- Taking over a session's PR, fixing red CI or merge conflicts for it.
- Changing `run-status.sh`'s states or `pr-state.sh`'s dwell limits.
- Recovering a run that the supervisor does not own; a daemon-side restart policy.
- Notifying beyond the existing *Report* and `PushNotification` of #1815.
