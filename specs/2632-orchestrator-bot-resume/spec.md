# Feature Specification: `/orchestrator-bot resume` continues a bot from its ledger

**Feature Branch**: `feat/2632_feat-skill-orchestrator-bot-resume-continues-a-bot`

**Created**: 2026-12-17

**Status**: Closed 2026-12-18 — shipped in PRs #2699, #2707; agent-run quickstart scenarios B4, B5, B6, B7c, B9 not yet run (ledger `followups`)

**Input**: Issue #2632: "Add `/orchestrator-bot resume` (optionally `resume <bot-name>`) to the
orchestrator-bot skill. In a fresh or cleared session, the command finds the ledger
`.orchestrator/<bot-name>.yml` (the only one, or the named one), rereads it, then runs
`list_sessions` and `list_worktrees`, continues the units without rebuilding the ledger, resends
nothing to healthy children, and reschedules the heartbeat. Today the skill only says 'on a restart
read the ledger first'; the invocation form and the steps are not defined."
Owner clarification on the issue (overrides the issue body's "refuses with a list of ledgers when
several exist"): "`resume` continues the last run. With no bot name it picks the most recently
active ledger (latest `last_tick`), without asking; `resume <bot-name>` names one. It does not start
a new run or rebuild the ledger."

## Context

The orchestrator bot keeps its whole state in a YAML ledger `.orchestrator/<bot-name>.yml`
(`bot-ledger` schema): units, queue, cap, priority, focus, events, `last_tick`. When the bot's own
session is cleared, restarted, or replaced by a new session, the owner today has no defined command
to pick the bot up again. The skill says only "on a restart read the ledger first, then
`list_sessions` and `list_worktrees` (unfiltered); continue, never rebuild", and the "Wake and
recover" section assumes a bot that still knows its name. This feature defines the invocation form
and the exact steps, so a resumed bot behaves like the same bot one heartbeat tick later.

## Clarifications

### Session 2026-12-17

- Q: How does a resume detect and refuse a second live bot on the same ledger? → A: The ledger records
  the bot's session id as an optional `owner`; resume refuses while `owner` is another live session
  and takes over (records its own id) when `owner` is the current session, absent, or not live.
  _(agent-resolved: .claude/skills/orchestrator-bot/supervisor.md#Restart, `supervisor.sh check-owner`)_
- Q: FR-017 bundles three outcomes with no scenarios. → A: Each outcome now has a Given/When/Then in
  its edge case. _(agent-resolved: review finding F2)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Resume the last bot without naming it (Priority: P1)

The owner's bot session was cleared (or crashed, or the owner opened a new session at the project
root). The owner types `/orchestrator-bot resume`. The bot picks the most recently active ledger,
says which one it picked, reconciles every unit against the live sessions and worktrees, leaves the
healthy children alone, recovers what needs recovering, schedules the heartbeat again and prints the
usual status block.

**Why this priority**: This is the common case and the reason for the issue: a bot that loses its
context must continue its run without the owner retyping its name, cap, focus or queue.

**Independent Test**: With two ledgers in `.orchestrator/` whose `last_tick` differ, run
`/orchestrator-bot resume` in a fresh session; the bot names the ledger with the later `last_tick`,
prints the status block from it, and the ledger's `units`, `queue` and `events` before the tick are
unchanged.

**Acceptance Scenarios**:

1. **Given** exactly one ledger in `.orchestrator/`, **When** the owner runs
   `/orchestrator-bot resume`, **Then** the bot resumes that ledger and says its name in its first
   line of output.
2. **Given** several ledgers with different `last_tick` values, **When** the owner runs
   `/orchestrator-bot resume`, **Then** the bot resumes the one with the latest `last_tick` without
   asking, and lists the other ledgers it did not pick with their `last_tick`.
3. **Given** a ledger with three `running` units whose sessions `list_sessions` reports as live,
   **When** the bot resumes, **Then** it sends no input of any kind (no orchestrator block, no
   `/speckit-autopilot resume`, no message) to any of those three sessions.
4. **Given** the resume finished its reconciliation, **When** the heartbeat's stop condition
   (FR-013) does not hold, **Then** a heartbeat is scheduled at the interval the skill's "Heartbeat" section sets, and the
   bot prints the `bot-status.sh` status block unchanged as its last output.

---

### User Story 2 - Resume a named bot (Priority: P1)

The owner runs more than one bot, or wants a bot that is not the most recent one, and types
`/orchestrator-bot resume <bot-name>`.

**Why this priority**: Without it, a less recent bot cannot be resumed at all once a newer ledger
exists.

**Independent Test**: With ledgers `bot-a` (older `last_tick`) and `bot-b` (newer), run
`/orchestrator-bot resume bot-a`; the bot resumes `bot-a`, and `bot-b.yml` is byte-for-byte
unchanged.

**Acceptance Scenarios**:

1. **Given** ledgers `bot-a` and `bot-b`, **When** the owner runs `/orchestrator-bot resume bot-a`,
   **Then** the bot resumes `bot-a` whatever the `last_tick` values are.
2. **Given** no ledger named `bot-c`, **When** the owner runs `/orchestrator-bot resume bot-c`,
   **Then** the bot refuses, lists the ledgers that exist (name and `last_tick`), creates no ledger
   and starts nothing.

---

### User Story 3 - Recover what is not healthy, the same way a wake does (Priority: P2)

On resume some units are not healthy: a child session died, a unit was waiting on a question from
the owner, a context reset was half done, a unit finished, or a queue slot is free. The resumed bot
handles each with the rule the skill already has for it, so resume adds no second recovery policy.

**Why this priority**: A resume after a long gap is when dead children and lost questions are most
likely; the rules exist, the resume must apply them.

**Independent Test**: Prepare a ledger with one `running` row whose session is absent from
`list_sessions`, one `asking` row with a `question` and `recommended`, and one `done` row with a
merged PR and `done_received: true`; run the resume; the dead child is restarted once with
`/speckit-autopilot resume` and its orchestrator block, the question is shown to the owner again as
an `ESC` message with its recommended option, and the done row goes through "Cleanup of done units".

**Acceptance Scenarios**:

1. **Given** a `running` row whose session is absent or stopped, **When** the bot resumes,
   **Then** it applies "Wake and recover" (restart once, resend the orchestrator block, escalate on
   a second death), and records a `restart` event.
2. **Given** an `asking` row, **When** the bot resumes, **Then** it shows the row's question to the
   owner again as an `ESC` message with its `recommended` option, and sends nothing to the asking
   child.
3. **Given** a row whose `news` is `reset requested` (no `reset done`) and whose session is
   `awaiting_input`,
   **When** the bot resumes, **Then** it continues "Context reset on request" from step 3 (sends
   the `reset-resume` message once) instead of sending `/clear` again.
4. **Given** `done` rows and a free slot under the cap, **When** the bot resumes, **Then** it runs
   "Cleanup of done units" and then `queue.sh pop`, exactly as one heartbeat tick does.

---

### Edge Cases

- **No ledger at all** (empty input): `/orchestrator-bot resume` refuses with "no bot ledger in
  `.orchestrator/`", suggests `/orchestrator-bot <bot-name> ...` to start a new bot, and creates
  nothing.
- **Ledger fails validation** (`schema.sh validate bot-ledger` reports a fault): when it is the
  selected ledger (the named one, or the top-ranked one with no name), the bot refuses, names it,
  prints the fault, and does not repair, rebuild, overwrite or fall back to an older ledger. A
  lower-ranked invalid ledger does not block the resume; it is only listed as invalid. A file whose
  `last_tick` cannot be read ranks as the oldest.
- **Two ledgers with the same latest `last_tick`**: the bot picks the one whose file was modified
  last, says it broke a tie, and lists the other.
- **A ledger with an empty `last_tick`** (a bot that never ticked) sorts as the oldest.
- **Another session is still acting as the same bot** (concurrency, Principle II: multi-session):
  two live bots on one ledger would both restart, relay and pop the queue. The bot records its own
  session id in the ledger as an optional `owner` field, the same rule the supervisor ledger uses
  (`supervisor.sh check-owner`: own, free, or held), both when it starts or wakes by
  `/orchestrator-bot <bot-name>` and on resume. A session is live when `list_sessions` lists it and its
  status is not `stopped`. On resume, from the `list_sessions` result already
  read: the owner is the current session or is not a live session (own or free): the bot
  writes its own session id as `owner` and goes on; the owner is another live session (held): the bot
  names that session, refuses, and changes nothing. A ledger with no `owner` is free.
- **Concurrent queue edits**: every ledger change made during the resume goes through the existing
  lock (`queue.sh`, `schema.sh` atomic replace), so a child or a script writing the ledger at the same
  moment does not lose an update.
- **A child's session id is reused or its worktree is gone**: a row whose worktree is absent from
  `list_worktrees` is reported, never recreated; ownership is checked with `runs-of-parent.sh` before
  any send, as today. *Given* a `running` row whose worktree is not in `list_worktrees`, *When* the bot
  resumes, *Then* it reports the row and creates no worktree and starts no session for it.
- **The daemon's `max_depth` dropped below the limit recorded in the ledger**: the bot lowers its
  limit to `max_depth`, tells the owner, and records the new limit in the ledger notes.
- **An assigned project that is not this one**: its rows stay `unreachable`; resume does not try to
  reach them.
  *Given* a row of project `other`, *When* the bot resumes, *Then* the row stays `unreachable` and no
  tool call names its worktree or session.
- **Resume in a session that is itself a child** (depth above 0): the bot refuses; a bot runs from
  the project root. *Given* a session whose `neighbourhood` depth is 1, *When* it runs
  `/orchestrator-bot resume`, *Then* it prints the refusal, reads no ledger and sends nothing.
- **Every row is finished** (every row is `failed`, `unreachable`, or `done` and either
  `worktree deleted` or reported to the user as not deletable): the bot prints the status and runs
  "Finish"; it schedules no heartbeat.
- **Browser differences** (Principle VI): not applicable; this feature changes a skill's text and
  its helper scripts, with no UI.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The orchestrator-bot skill MUST accept `resume` and `resume <bot-name>` as its
  arguments, and its argument hint MUST show both forms.
- **FR-002**: With no name, resume MUST rank the ledgers in `.orchestrator/` by `last_tick` (latest
  first; ties broken by the latest file modification time; an empty or unreadable `last_tick` ranks
  last) and select the top one without asking. When the top one is invalid it MUST refuse as in
  FR-005, never fall back to an older ledger. The bot MUST print the selected bot's name and the
  other ledgers with their `last_tick`, marking the invalid ones.
- **FR-003**: With a name, resume MUST select `.orchestrator/<bot-name>.yml`; when that file does not
  exist it MUST refuse, list the existing ledgers (name and `last_tick`), and change nothing.
- **FR-004**: When no ledger exists, resume MUST refuse and point to the command that starts a new
  bot; it MUST NOT create a ledger.
- **FR-005**: Resume MUST validate the selected ledger with the `bot-ledger` schema before it reads
  the live state or changes anything, and refuse on a fault, naming the file and the fault and
  leaving it unchanged.
- **FR-006**: Resume MUST NOT rebuild, re-create or reorder the ledger: rows, queue order, `cap`,
  `priority`, `focus`, `notes`, `removed` and existing `events` stay as they were; it only appends
  events and updates rows as the existing rules direct.
- **FR-007**: Resume MUST read the live state with one `neighbourhood`, one `list_sessions` and one
  unfiltered `list_worktrees` call, and decide each row's health from them plus the per-tick
  monitoring the skill already runs (the last ~12 lines of `read_session_output` of each running
  session, which shows a CI wait, a `/clear` request, a context over the cap, a stall or a question
  in a dialog); it MUST NOT read more of a child's output than that.
- **FR-008**: Resume MUST send no input to a child whose row is `running` (or CI-waiting) and whose
  session is live; in particular it MUST NOT resend the orchestrator block or
  `/speckit-autopilot resume` to it.
- **FR-009**: For a dead child resume MUST apply the existing "Wake and recover" rule (one restart
  with the orchestrator block, then escalate), counting restarts already recorded in the ledger's
  `events`.
- **FR-010**: For an `asking` row resume MUST show the stored question to the owner again as an
  `ESC` message with its recommended option, since a fresh session no longer holds it.
- **FR-011**: For a row whose `news` says `reset requested` with no later `reset done`, resume MUST
  continue "Context reset on request" at step 3 (one `reset-resume` message once the session is
  `awaiting_input`), never repeat `/clear`. The reset steps are recorded in the row's `news` (the
  skill's "Write `reset requested` in the ledger row"; `news` is the `bot-row` schema's free-text
  field) and a `reset` event.
- **FR-012**: After reconciliation resume MUST run "Cleanup of done units" and "Queue"
  (`queue.sh pop` when a slot is free), the same as one heartbeat tick.
- **FR-013**: Resume MUST schedule the heartbeat at the interval the "Heartbeat" section sets unless
  the skill's step-7 stop condition holds (every row is `failed`, `unreachable`, or `done` and either
  `worktree deleted` or reported to the user as not deletable); when it holds, resume schedules no
  heartbeat and runs "Finish".
- **FR-014**: Resume MUST end with the `bot-status.sh` status block, printed unchanged, and set
  `last_tick`, as a heartbeat tick does.
- **FR-015**: Resume MUST apply the depth limit recorded in the ledger, lowered to the daemon's
  current `max_depth` when that is smaller, and tell the owner when it lowers it.
- **FR-016**: The skill's "Ledger" and "Wake and recover" sections MUST point to the resume steps
  instead of the one-line "on a restart read the ledger first".
- **FR-017**: Resume MUST refuse when it runs in a session whose `neighbourhood` depth is above 0
  (a bot runs from the project root); MUST report, never recreate, a row whose worktree is absent
  from `list_worktrees`; and MUST leave rows of an assigned project that is not this one
  `unreachable` without trying to reach them.
- **FR-018**: Resume MUST refuse when a second bot session is live on the same ledger, by the
  `owner` rule of the edge case above: it records its session id as `owner` when the ledger is own
  or free, and refuses, naming the owner and changing nothing, when `owner` is another live session.
  *Given* `owner` names a session that `list_sessions` shows live and is not the current one,
  *When* the user runs resume in another session, *Then* it refuses; *Given* `owner` names a session
  absent from `list_sessions`, or listed as `stopped`, *Then* resume takes over and records its own
  id. A bot started or woken by `/orchestrator-bot <bot-name>` records its own id as `owner` by the
  same rule, so a resume while that bot is live is refused.

### Key Entities

- **Bot ledger**: `.orchestrator/<bot-name>.yml`, the `bot-ledger` schema; holds the units, queue, the optional `owner` session id,
  cap, priority, focus, events, notes and `last_tick`. Resume reads it and appends to it; it never
  re-creates it.
- **Unit row**: one `bot-row`; its `state`, `session`, `worktree`, `question`, `resets` and the
  unit's events decide what resume does for it.
- **Live state**: the `neighbourhood`, `list_sessions` and `list_worktrees` results read once per
  resume.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a fresh session the owner resumes the last bot with one command of two words and no
  further input in 100% of runs where at least one valid ledger exists.
- **SC-002**: A resume over a ledger whose children are all healthy sends 0 messages to children.
- **SC-003**: After a resume, the ledger's rows, queue order and pre-existing events are unchanged
  except for changes the recovery, cleanup and queue rules make, verified by comparing the file
  before and after.
- **SC-004**: Every refusal (no ledger, unknown name, invalid ledger, second live bot) changes 0
  files and starts 0 sessions.
- **SC-005**: A resume costs no more tool calls than one heartbeat tick plus the ledger selection
  (one listing of `.orchestrator/` and one validation per ledger listed), one `whoami` for the
  bot's own session id and one owner check.

## Out of scope

- Supervisor mode (`/orchestrator-bot supervise ...`, `.autopilot/supervisor.md`): it has its own
  *Restart* section.
- Event-driven wakes from the daemon (the heartbeat stays a stopgap).
- Re-adopting worktrees whose `parent` was lost (gap 1 of
  `docs/design/orchestrator-process-gaps.md`, #2600).
- Cross-project bots (#2286 M3).
- Resuming a child unit: that is `/speckit-autopilot resume`.

## Assumptions

- The resumed bot runs in the same worktree as the original bot (the project root, ref `default`),
  so ownership by worktree `parent` (`runs-of-parent.sh`) still holds and children's
  `send_parent_input` still reach it.
- `.orchestrator/` holds only bot ledgers (`*.yml`); other files there are ignored.
- The heartbeat interval and mechanism (`ScheduleWakeup` or `/loop`) stay as the "Heartbeat"
  section defines them.
- Restart counts for "Wake and recover" are taken from the ledger's `restart` events, so a resume
  does not reset the one-restart limit.
- The feature is skill text plus, where a step is mechanical (ledger selection), a script with a
  shell test; the plan decides which.
