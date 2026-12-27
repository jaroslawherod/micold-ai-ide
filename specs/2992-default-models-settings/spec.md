# Feature Specification: Default models for coordinators and workers in Settings

**Feature Branch**: `claude/project-thread-en96qp`

**Created**: 2026-12-25

**Status**: Closed 2026-12-26 — shipped in PR #3035 (design and code) and the close PR (tests of the
replacement wiring and of the keyboard path; see [tdd/verification.md](tdd/verification.md))

**Input**: User description: "at settings it should be allowed to select default model for coordinator
and worker and that should be allowed to change at runtime" (issue #2992: Choose default models for
coordinators and workers in Settings).

## Background: what this builds on

- #2811 (`specs/2811-coordinator-model-effort/`, merged in PR #2813) gives each coordinator a choice of
  model and effort for itself and a default model and effort for its workers: the stored choices, the
  pickers in the coordinator dialog ("New coordinator", "Edit projects and models"), the start of a
  session on a chosen model, the refusal handling, and the display of what the coordinator runs on and
  what its new workers start on. **This feature reuses all of that.** The models offered there are
  "Default", `sonnet`, `opus` and `haiku`.
- In #2811 a coordinator value left at "Default" means that the session starts on the AI CLI's own
  default. Nothing can be set once for the whole installation: every coordinator has to be set by hand.
- This feature adds one level below #2811's choices: two installation-wide defaults, set in Settings.
- **PR #2990 (issue #2989)** replaced the coordinator page with the coordinator desk and kept the
  coordinator dialog. It merged while this was built (668a81a97), so User Story 4 applies to the desk.
  This spec was written before that and speaks of the *coordinator view*, on either.

**Terms**: a *worker* is a session that a coordinator starts, by creating a worktree or by starting a
queued task, on a shared machine or on one of its own. A coordinator's `create_session` starts no
session: it gives a running worker its next prompt, on another model only if the call names one. The
*coordinator view* is where the client shows one coordinator with its state and actions: the
coordinator desk (#2990), the coordinator page before it. A *Settings default* is
one of the two values this feature adds. The *CLI's default* is the model the AI CLI runs when no model
is named. The *installation* is the scope in which users share coordinators (a tenant).

## Clarifications

### Session 2026-12-25

- Q: When the session of a queued task's worker cannot be resumed and a new one takes its place, which
  model does the new one start on? → A: The model of the session it replaces, a changed default
  notwithstanding; where that session is no longer known, it is resolved as any start of a worker
  (FR-005). _(agent-resolved: crates/micold-orchestrator/src/coordination/board_sessions.rs#replace,
  "starts on what the replaced one was on"; issue #2992#Acceptance, a worker started afterwards "with
  no choice of its own, runs on the matching default")_
- Q: What does the coordinator view show for a coordinator at "Default" while its session runs, and while
  none runs? → A: While it runs, what that session runs on: its reported model, else the model it was
  started on or switched to, else plain "Default", never a Settings default it was not started on. While
  none runs, what the next start uses. _(agent-resolved: specs/2811-coordinator-model-effort/spec.md#FR-008,
  "current" is what the session runs; User Story 4, scenarios 3 and 4)_
- Q: Is a default stored when it is picked, or by a Save button? → A: When it is picked. _(agent-resolved:
  specs/2811-coordinator-model-effort/spec.md#FR-005, "stored at once";
  apps/client/src/features/fleet/DaemonSettingsSection.tsx, single settings are stored as they are
  switched)_
- Q: Does a viewer see the two defaults in Settings? → A: No, Settings shows a viewer a read-only notice
  in place of its sections; a viewer sees a default where it applies, in the coordinator view.
  _(agent-resolved: apps/client/src/features/platform/settings/SettingsPage.tsx#ViewerSettings, #1736 D3)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Choose the default models in Settings (Priority: P1)

A user opens Settings and picks the model that coordinators run on by default and, separately, the
model that workers run on by default. Coordinators and workers started afterwards, with no model
choice of their own, run on them.

**Why this priority**: This is the request. Without it, every coordinator has to be set one by one.

**Independent Test**: Pick a coordinator default and a different worker default in Settings, create a
coordinator without choosing any model and let it start a worker. The coordinator runs on the first
and the worker on the second.

**Acceptance Scenarios**:

1. **Given** the coordinator default is M1 and a new coordinator has its own model at "Default",
   **When** its session starts, **Then** it starts on M1.
2. **Given** the worker default is M2 and a coordinator has its workers' model at "Default", **When** a
   worker is started without naming a model, through any start path, **Then** it starts on M2.
3. **Given** both Settings defaults are at "Default", **When** a coordinator or worker without a choice
   of its own starts, **Then** it starts exactly as it did before this feature.
4. **Given** the model pickers in Settings, **When** the user opens them, **Then** they offer
   "Default" and only the models that the AI CLI of those sessions accepts.
5. **Given** both defaults are set, **When** the installation is restarted, **Then** Settings shows the
   same two values, and sessions started afterwards run on them.
6. **Given** a viewer, or a coordinator or worker, **When** it requests a change of a default, **Then**
   the request is refused, nothing changes and no audit entry is added.
7. **Given** an owner or operator, **When** they change a default, **Then** one audit entry records
   the actor, the default and the values before and after.
8. **Given** a change request naming a model the picker does not offer, **When** it is handled,
   **Then** it is refused with a reason and nothing changes.

---

### User Story 2 - Change a default while Micold runs (Priority: P1)

A user changes a default in Settings while coordinators and workers are running. Sessions started
afterwards use the new value; nothing running is restarted or switched, and nothing is redeployed.

**Why this priority**: The user asked for it explicitly ("change at runtime").

**Independent Test**: With a coordinator and a worker running, change the worker default from M1 to M2
and start another worker. The first worker stays on M1 and the second starts on M2.

**Acceptance Scenarios**:

1. **Given** a worker started on the worker default M1 is running, **When** the user changes the
   default to M2, **Then** that worker keeps running on M1, without a restart, and the next worker
   without a choice starts on M2.
2. **Given** a running coordinator without a choice of its own, **When** the user changes the
   coordinator default to M2, **Then** its running session is not changed, and its next start ("Start
   again", a recovery or a restore) uses M2.
3. **Given** a queued task, **When** the worker default changes before the task is started, **Then**
   its worker starts on the default in force when it starts.
4. **Given** a default is set, **When** the user sets it back to "Default", **Then** sessions started
   afterwards without a choice run on the CLI's default.

---

### User Story 3 - A choice closer to the session wins (Priority: P1)

A user who has chosen a model for one coordinator, for its workers or for one worker keeps that choice
whatever the Settings defaults are.

**Why this priority**: Without it, setting a default would silently override deliberate choices.

**Independent Test**: Set both Settings defaults, then create a coordinator with its own model and its
own worker default. Its session and its workers run on its own choices.

**Acceptance Scenarios**:

1. **Given** the coordinator default is M1 and a coordinator's own model is M2, **When** its session
   starts, **Then** it starts on M2.
2. **Given** the worker default in Settings is M1 and a coordinator's worker default is M2, **When** it
   starts a worker without naming a model, **Then** the worker starts on M2.
3. **Given** any defaults, **When** a worker is started with model M3 named, **Then** it starts on M3.
4. **Given** a coordinator that has chosen an effort but no model, **When** its session starts,
   **Then** it starts on the Settings default model and on the chosen effort.

---

### User Story 4 - See which default applies (Priority: P2)

Where a coordinator's model or its workers' model is at "Default", the user sees which model that
means now, without opening Settings.

**Why this priority**: "Default" no longer always means the CLI's default, so the bare word would
leave the user guessing; the feature works without it.

**Independent Test**: Set the worker default to M and open a coordinator whose workers' model is at
"Default". The coordinator view shows "Default" together with M.

**Acceptance Scenarios**:

1. **Given** the worker default is M, **When** the user views a coordinator whose workers' model is at
   "Default", or opens the coordinator dialog, **Then** the value reads as "Default" with M named.
2. **Given** both Settings defaults are at "Default", **When** the same places are viewed, **Then**
   they read as #2811 shows them.
3. **Given** a coordinator view is open, **When** the worker default is changed in Settings by
   anyone, or the coordinator default while its session is not running, **Then** the view shows the
   new value without a reload.
4. **Given** a running coordinator that started on M1, **When** the coordinator default becomes M2,
   **Then** the view still shows what the session runs on, and the dialog shows "Default" with M2
   for the next start.
5. **Given** a coordinator whose running session was started on the CLI's default and has not reported
   its model, **When** the coordinator default is set to M, **Then** the view shows plain "Default" for
   it until its next start.

---

### Edge Cases

- **No value stored** (a new or an upgraded installation): both defaults are "Default", and every
  session starts as before.
- **A model the CLI refuses at start** (for example withdrawn since it was picked): handled as #2811
  handles a refused choice; a default never stops or fails a start.
- **A stored default that is no longer offered**: Settings still shows the stored name, so that the
  user sees it and can replace it; it is never silently replaced.
- **A worker started as a session that takes no model** (not structured, or on an AI CLI without model
  choice): the default is skipped and the start goes ahead as before.
- **A start that explicitly asks for `"default"`** as its model: it gets the CLI's default, as #2811
  defines; the Settings default does not replace it.
- **One coordinator should run on the CLI's default while a Settings default is set**: not offered;
  the user names a model for that coordinator instead (see Assumptions).
- **A change while a start is in flight**: that session starts on one value, never on a mix.
  A worker's start keeps the value read when it was accepted, also where it then waits for its machine
  or is repeated. A coordinator's start is handled when its session is actually started: one that waits
  for its machine takes the value in force then, and a repeated attempt is a new start.
- **A worker whose session is resumed** (after a pod restart, or "Start session"): it keeps the model it
  was started on or switched to since; a changed default does not affect it. The same holds for a
  worker started on the CLI's default before a default was set, and for a coordinator's session that is
  resumed rather than started anew.
- **A worker whose session is replaced** (a queued task's session that could not be resumed): the new
  session starts on the model of the one it replaces; where that one is no longer known, on the model
  FR-005 gives.
- **Two users change defaults at about the same time**: changes to different defaults are both kept; for
  the same default the last one stored wins. Every open Settings page shows the result.
- **A change cannot be stored**: Settings says so, and shows and keeps the value in force.
- **The connection is lost while Settings is open**: the pickers do not present an unsent change as
  stored.
- **Many coordinators at once**: all share the two defaults, but each keeps its own choices; one
  coordinator's choice never becomes another's or changes a default.
- **Browsers and phones**: both pickers work in every supported browser, by keyboard, in right-to-left
  layout, and at phone width without horizontal scrolling.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The installation MUST hold two values: a default model for coordinators and a default
  model for workers, each "Default" (none) or a named model. Both start at "Default", are independent
  of each other, and survive a restart and an upgrade. One installation's defaults MUST NOT
  apply to, or be shown in, another.
- **FR-002**: Settings MUST show users who may change Settings both values, each labelled for what it
  applies to, and let them change each on its own; a pick is stored at once, without a Save step. A
  short text MUST say that a change applies to sessions started afterwards and that a choice made for a
  coordinator or worker wins.
- **FR-003**: Each picker MUST offer "Default" and only the models #2811 offers for the same kind of
  session. A change request with any other or a malformed value MUST be refused with a reason and
  change nothing.
- **FR-004**: The model of a coordinator's session MUST be, at every start where #2811 applies the
  coordinator's own choice: the coordinator's own model if named; else the coordinator default in
  Settings if named; else the CLI's default.
- **FR-005**: The model of a worker MUST be, when it is started and through every start path: the model
  named for that worker (an explicit `"default"` means the CLI's default); else its coordinator's worker
  default if named; else the worker default in Settings if named; else the CLI's default. A session that
  replaces a worker's session starts on the model of the replaced one where that is known.
  For a replacement whose replaced session is no longer known, "worker default" here means the
  model only; its effort is as before this feature, and a model named only at the original start is
  not recovered.
- **FR-006**: Only the model is resolved through the Settings defaults. The effort MUST be resolved as
  #2811 defines, independently of where the model came from.
- **FR-007**: A changed default MUST apply to every start handled after it is stored, without a
  restart or redeployment of anything, and MUST NOT restart, switch or otherwise change any running
  session or any resumed session.
- **FR-008**: With both defaults at "Default", every start MUST be the same as without this feature. The
  one exception is a replacement for a session no longer known (FR-005): it takes its coordinator's
  worker default, which #2811 left out there.
- **FR-009**: A default MUST NOT stop, fail or delay a start: a refused model, or a session that takes no
  model, is handled as in #2811 (its FR-003a and FR-004a).
- **FR-010**: Changing a default MUST be possible only for users who may change Settings (owner or
  operator). A viewer's request MUST be refused with nothing changed, and no coordinator or worker
  may change a default.
- **FR-011**: Each change of a default MUST add one audit entry with the actor, the default concerned and
  the value before and after. A refused request, or one that changes nothing, adds none.
- **FR-012**: Open Settings pages MUST show a stored change made by anyone without a reload. A change that
  could not be stored MUST be reported there, and the value in force shown.
- **FR-013**: Where #2811 shows a coordinator's or its workers' model as "Default" for sessions still to
  start (coordinator view and dialog), the named Settings default, if any, MUST be shown with it, and
  follow changes without a reload. While the coordinator's session runs, the coordinator view MUST show
  what that session runs on: its reported model, else the model it was started on or switched to, else
  plain "Default". While none runs, it MUST show what the next start uses. This holds for every user who
  may open the view, and on whichever page the view is. Worker rows are unchanged from #2811. Unlike #2811 as merged, an ended session's model is not shown while no
  session runs.
- **FR-014**: Every new text MUST be translatable and present in every shipped language, and every new
  visual MUST use the theme's tokens only, in light and dark. No new text may name a daemon, pod or
  node.
- **FR-015**: The user guide MUST describe both defaults, the order of precedence and when a change
  takes effect. Where it, or a tool description a coordinator reads, says since #2811 what a start that
  names no model runs on, that text MUST be true with a Settings default set.

### Out of scope

- Effort defaults, and automatic choice of a model.
- Switching the model of running sessions from Settings; a running session's model is changed in its
  own chat.
- Sessions a user starts directly, not through a coordinator.
- Defaults per project, per user or per AI CLI, and a choice of the AI CLI.
- The main screen's own design (#2989, PR #2990).

### Key Entities

- **Settings default models**: one pair for the installation: the coordinator default model and the
  worker default model, each "Default" or a named model.
- **Model of a start**: the one model a session starts on, resolved once when its start is handled (see *Edge Cases*), from
  the levels in FR-004 or FR-005.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of tested starts without a closer choice, a coordinator runs on the coordinator
  default and a worker on the worker default, for every start path.
- **SC-002**: In 100% of tested combinations of the levels in FR-004 and FR-005, the closest named choice
  wins.
- **SC-003**: After a change of a default, 0 running sessions are restarted or change model, and the next
  start without a closer choice uses the new value with no restart of Micold.
- **SC-004**: With both defaults at "Default", all start tests that existed before the feature pass
  unchanged.
- **SC-005**: A user can set both defaults from the open Settings page in under 30 seconds and finds the
  same values there after a restart.
- **SC-006**: 0 models outside the offered list can be stored as a default.
- **SC-007**: End-to-end tests cover the chain from a pick in Settings to a session started on it: a
  browser test in every supported browser against the mock API; shared request and push vectors checked
  against both the mock and the real orchestrator; shared resolution vectors checked against the core's
  resolution and the mock; and a test with a real orchestrator
  and daemon that observes the model the session was started with.

## Assumptions

- **#2811 as merged.** This spec was checked against the merged code (7017fed7f), which is the baseline
  of "as in #2811" here.
- **The coordinator view moved.** PR #2990 merged with #2811's two lines in the desk's header, and User
  Story 4 applies to them there. On a phone the chat leaves both out while something waits for the user
  (#2989 SC-002); every other view of the coordinator has them.
- **"Default" on a coordinator follows Settings.** #2811's "Default" records that no choice was made, and
  the issue says that a session "with no choice of its own" runs on the matching default. Hence existing
  coordinators left at "Default" follow the Settings defaults too, at their next start, and no third
  value ("the CLI's default") is added for one coordinator.
- **One pair per installation.** "Installation" is the scope in which users share coordinators (a
  tenant). The issue asks for "the whole installation"; the values are not per user or per browser.
- **Workers are those a coordinator starts.** This is #2811's meaning of the word, so sessions started by
  hand are not affected.
- **Resolved at the start.** The model a worker started on belongs to its session from then on, which
  keeps it unchanged when it is resumed, as the issue requires for running sessions.
- **Who may change it.** Owners and operators, as for the rest of Settings and for #2811's choices.
- **Sessions on a daemon too old to take a model at start** start on the CLI's default, as in #2811.
