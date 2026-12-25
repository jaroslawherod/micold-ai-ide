# Feature Specification: Choose the model and effort of a coordinator and of its workers

**Feature Branch**: `feat/2811_choose-the-model-and-effort-of-a-coordinator-and`

**Created**: 2026-12-21

**Status**: Draft

**Input**: User description: "Issue #2811: Choose the model and effort of a coordinator and of its
workers. When I create a coordinator I cannot say which model and effort it runs on, nor which the
worker sessions it starts run on, so cost and quality are fixed by defaults I cannot change. I want
to select a model and an effort level for the coordinator and, separately, for its workers, and have
those choices honoured." Part of the coordinator work in #2778.

## Background: what exists today

- Every session already has a stored model choice and effort choice (`default` or a named
  value), used on each launch; a running structured session's model and effort can be changed from
  its composer chips without a restart. The pickers offer the models and effort levels the session's
  AI CLI reports, and a fixed fallback list when it reports none.
- A coordinator (#2451, #2778) is created in the web client from the "New coordinator" dialog with a
  name and a selection of projects; its own session is started by the runtime and shown as the
  coordinator page's chat. Nothing on the coordinator record names a model or an effort, so the
  coordinator session always starts on the CLI's defaults.
- The coordinator starts workers with `create_session` (which already accepts an optional model and
  effort per call) or with `start_task` (which accepts neither). A worker started without a choice
  runs on the CLI's defaults.
- The coordinator page lists the children (state, project, pull requests, activity), but no row and
  no part of the header shows a model or an effort.

## Clarifications

### Session 2026-12-21

- Q: Is a change of the coordinator's own model or effort also applied live to its running session,
  or only stored for its next start? → A: Only stored, for its next start ("Start again", a recovery,
  a restore); the running coordinator session is not changed. To change the running one, the user
  uses the Model and Effort chips of its chat on the coordinator page, as for any session.
  _(agent-resolved: issue #2811#Acceptance — "takes effect for sessions started afterwards and does
  not restart running ones"; apps/client/src/features/coordinators/CoordinatorPage.tsx:222 — the
  coordinator chat is the session's own `SessionContent`, with its composer chips)_
- Q: When the CLI refuses a stored model or effort at a session's start, does the session start on
  the CLI's default or does the start fail? → A: The session starts: a stored choice never stops or
  fails a start. The daemon's existing handling of a refused stored choice applies unchanged (an
  unsupported effort is not named, so the CLI's default applies; a refused model shows the CLI's
  refusal in the session as today). _(agent-resolved: specs/1554-structured-effort-switch/spec.md#FR-010a;
  specs/1737-web-model-picker/spec.md#Clarifications — refusal at launch reuses the daemon's existing
  handling)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Pick the coordinator's model and effort when creating it (Priority: P1)

A user creating a coordinator picks a model and an effort level for the coordinator itself in the
"New coordinator" dialog, and the coordinator's session starts on them.

**Why this priority**: The coordinator runs for a long time and its cost and quality are the first
thing the issue says the user cannot control.

**Independent Test**: Create a coordinator with a chosen model and effort; once it is running, its
session reports that model and effort, and the coordinator page shows them.

**Acceptance Scenarios**:

1. **Given** the "New coordinator" dialog, **When** the user picks model M and effort E and
   creates the coordinator, **Then** the coordinator's session starts on M and E.
2. **Given** the "New coordinator" dialog, **When** the user leaves both at "Default" and creates
   the coordinator, **Then** the coordinator's session starts exactly as it does today (CLI
   defaults, no model or effort argument added).
3. **Given** the dialog's model and effort pickers, **When** the user opens them, **Then** they
   offer only "Default" and the models and effort levels the coordinator session's AI CLI accepts.

---

### User Story 2 - Pick a default model and effort for the coordinator's workers (Priority: P1)

A user sets, for a coordinator, a default model and effort level for its workers. Every worker the
coordinator starts runs on them, unless that worker is started with its own choice.

**Why this priority**: Workers are many and do most of the work, so their model and effort drive
most of the cost.

**Independent Test**: Set a coordinator's worker default to model M and effort E; have the
coordinator start a worker without naming a model or effort; the worker runs on M and E.

**Acceptance Scenarios**:

1. **Given** a coordinator whose worker default is M and E, **When** it starts a worker without
   naming a model or effort (by creating a session or by starting a queued task), **Then** the
   worker's session starts on M and E.
2. **Given** a coordinator whose worker default is M and E, **When** it starts a worker naming
   model M2 (and no effort), **Then** the worker starts on M2 and effort E: a value named for the
   worker replaces the default for that value only.
3. **Given** a coordinator with no worker default, **When** it starts a worker without a choice,
   **Then** the worker starts exactly as it does today.
4. **Given** the "New coordinator" dialog, **When** the user picks a worker default there, **Then**
   it is stored with the coordinator and applies to its first worker.

---

### User Story 3 - Change the choices of an existing coordinator (Priority: P2)

A user changes a coordinator's own model and effort, or its workers' default, after creating it.
The change applies to sessions started afterwards and restarts nothing that is running.

**Why this priority**: The right model is often clear only after seeing the coordinator work.

**Independent Test**: With a coordinator running and one worker running, change the worker default
from M to M2; the running worker stays on M; the next worker the coordinator starts runs on M2.

**Acceptance Scenarios**:

1. **Given** a running coordinator with a running worker on M, **When** the user changes the worker
   default to M2, **Then** the running worker keeps M and is not restarted, and the next worker
   started runs on M2.
2. **Given** a running coordinator on M, **When** the user changes the coordinator's model to M2,
   **Then** the coordinator session is neither restarted nor switched: it keeps running on M, and its
   next start ("Start again", a recovery or a restore) uses M2 (FR-003). The running session's model
   is changed only from its own chat's Model chip, as for any session.
3. **Given** a queued task, **When** the worker default changes before the task is started,
   **Then** the worker started for it runs on the default in force when it starts.

---

### User Story 4 - See what the coordinator and each worker run on (Priority: P2)

From the coordinator page the user sees the coordinator's current model and effort, the workers'
default, and the current model and effort of each worker.

**Why this priority**: Without it the user cannot check that a choice was honoured or why a worker
costs what it does.

**Independent Test**: Open a coordinator page with a coordinator and two workers on different models;
each shows its own model and effort, and the header shows the coordinator's and the workers'
default.

**Acceptance Scenarios**:

1. **Given** a coordinator page, **When** it is shown, **Then** the header shows the coordinator's
   current model and effort and the workers' default model and effort, each shown as FR-008
   says.
2. **Given** a coordinator with workers, **When** the children are shown, **Then** each row shows
   that worker's current model and effort.
3. **Given** a worker whose model or effort changes while it runs (for example from its own
   composer), **When** the change takes, **Then** its row shows the new value without a reload.

---

### Edge Cases

- A worker started with its own model and effort: the default does not apply to it; its row shows
  its own values.
- A model or effort the CLI refuses at a session's start (for example a model withdrawn since it was
  picked, or an effort level the chosen model does not support): the session still starts; a stored
  choice never stops or fails a start. The daemon's existing handling of a refused stored choice
  applies unchanged (FR-003a).
- A worker started as a session that takes no model or effort choice (not structured, or on an AI
  CLI without such choices): the default is skipped, the start goes ahead as today (FR-004a).
- An effort level the chosen model does not support is not offered next to that model; a stored
  pair that became unsupported is handled as a refusal at the start (above).
- The coordinator session is recovered or restored after a failure: it starts on the coordinator's
  stored choice, not on the CLI's defaults.
- A viewer opens the coordinator page: the choices are shown, but no control to change them is
  offered, and a change request from a viewer is refused with nothing changed.
- The coordinator (an agent) cannot change its own choice nor its workers' default: only a user can.
- Choosing "Default" again after a named value clears the choice: later sessions start as they do
  today.
- A coordinator created before this feature has no choices: it and its workers behave as today.
- The orchestrator restarts: the stored choices survive and apply to sessions started afterwards.
- Two users change the same coordinator's choices at about the same time: the last change stored
  wins, every open coordinator page shows it, and the audit holds both.
- The worker default changes while a worker start is in flight: the worker starts on the default read
  when its start was handled, never on a mix of the old and the new values.
- Several coordinators run at once with different choices: each coordinator's workers start on its
  own default, never on another coordinator's.
- The pickers and the shown values work in every supported browser and on a phone-width screen,
  where the coordinator page's regions are tabs (#2778 FR-004): the values stay visible in the header
  and the rows, and the dialog's pickers stay reachable without horizontal scrolling.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A coordinator holds two choices: its own model and effort, and a default model and
  effort for its workers. Each of the four values is "Default" (none) or a named value. They are
  stored with the coordinator and survive an orchestrator restart.
- **FR-002**: The "New coordinator" dialog offers a model and an effort picker for the coordinator
  and a model and an effort picker for its workers, each preset to "Default". Creating with all four
  at "Default" behaves exactly as today.
- **FR-003**: The coordinator's session starts on the coordinator's own choice whenever it starts:
  the first start, "Start again", a recovery and a restore. A "Default" value adds nothing to the
  start, as today.
- **FR-003a**: A stored or defaulted model or effort never stops or fails a start of the coordinator
  or of a worker: a choice the CLI refuses at the start is handled as the daemon already handles a
  refused stored choice of any session (an effort the model is known not to support is not named,
  so the CLI's default applies; a refused model shows the CLI's refusal in the session).
- **FR-004**: A worker the coordinator starts, through any of its start paths (creating a session,
  starting a queued task), starts on the worker default for each value the start does not name. A
  value named by the start replaces the default for that value only. A value that is "Default" in
  both starts as today.
- **FR-004a**: A model or effort choice applies only to a session that accepts one (today a
  structured session of an AI CLI that takes a model and effort). A worker started as a session
  that does not (for example started explicitly as not structured, or on an AI CLI that takes no
  such choice) is started as today: the worker default is skipped for it, the start is not refused
  and not forced into another kind, and its row shows "Default". The same holds for the
  coordinator's own session and its own choice (FR-003).
- **FR-005**: A user can change the coordinator's own choice and the workers' default of an existing
  coordinator from its page. A change is stored at once, applies to sessions started afterwards, and
  never restarts or changes a running session, the coordinator's own included.
- **FR-006**: The pickers offer "Default" and only the models and effort levels the AI CLI of the
  sessions they apply to accepts, the same lists a session's own chips offer today (the fixed model and
  effort lists, research R3); an effort is not filtered by the chosen model, since nothing reports
  a model's supported levels before a session of it runs (research R4), and a pair the model does
  not support is handled at launch as today (FR-003a). A request naming a value outside those
  lists, or a malformed one, is refused with a reason and changes nothing.
- **FR-007**: Setting or changing the choices is a user-only write: an owner or operator may do it; a
  viewer is refused as forbidden with nothing changed; no coordinator or worker tool can do it.
- **FR-008**: The coordinator page's header shows the coordinator's current model and effort and the
  workers' default; each child row shows that worker's current model and effort. "Current" means
  what the session runs (as its CLI last reported) and, before the CLI has reported, the stored
  choice. A value with no choice and nothing reported shows "Default"; once the CLI has reported
  the model a session runs, that reported model is shown (the CLI reports no running effort, so the
  effort shown is the stored choice, research R6). A worker start that names `"default"` for a value
  keeps the CLI's own and is not replaced by the worker default. A daemon that does not announce
  `session-picks/1` starts sessions as today, so SC-001 and SC-002 apply to daemons that do.
- **FR-009**: The shown values update without a reload when a choice is changed by anyone or a
  running session's model or effort changes.
- **FR-010**: Every change of a coordinator's choices appends one audit entry naming the actor, the
  coordinator and the values before and after; a refused or unchanged request appends none.
- **FR-011**: No new string, answer or row added by this feature names a daemon, pod or node
  (consistent with #2778 FR-007, FR-013).

### Key Entities

- **Coordinator choices**: per coordinator, its own model choice and effort choice, and the worker
  default model choice and effort choice; each "Default" or a named value.
- **Worker start**: the model and effort a worker is started on, resolved when the start is handled
  from the start's own values and the coordinator's worker default.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of tested starts, a coordinator created with a chosen model and effort has its
  session on them, including after "Start again" and a recovery.
- **SC-002**: In 100% of tested worker starts without their own choice, the worker runs on the
  coordinator's worker default; with their own choice, on that choice.
- **SC-003**: After a change of the worker default, 0 running workers are restarted or change model
  or effort, and the next worker started runs on the new default.
- **SC-004**: With no choices made, coordinator and worker starts are identical to today's (no added
  model or effort argument), checked by the existing tests passing unchanged.
- **SC-005**: A user can tell what the coordinator and each worker run on from the coordinator page
  alone, without opening any session.
- **SC-006**: 0 values outside the CLI's accepted lists can be stored through the dialog or the
  change request.

## Assumptions

- Per-task choices in the queue (a model or effort set on one queued task) are out of scope; the
  coordinator can still name a model and effort per worker when it creates a session.
- Automatic model selection by task cost or difficulty, and per-flow defaults of the autopilot, are
  out of scope (issue).
- The coordinator's session and its workers run the tenant's default AI CLI, as today; choosing the
  AI CLI itself is out of scope.
- The coordinator page in the web client is the "coordinator overview" of the issue; the desktop
  client has no coordinator page and is not changed.
- Permission mode, the third session choice, is not part of this feature.
