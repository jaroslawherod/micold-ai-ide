# Feature Specification: MCP chooses model, effort and permission mode for new sessions

**Feature Branch**: `claude/project-thread-kkz7cd`

**Created**: 2026-12-06

**Status**: Draft

**Input**: GitHub issue #2226. jaro: "allow also mcp to select other session parameters like model,
effort and permission mode". Optional model, effort and permission mode (Auto, Default, Accept
edits, Plan, Bypass, as the web New session dialog of #2206) on the MCP tools that create sessions;
defaults unchanged; Bypass over MCP refused unless an explicit confirm flag is set; e2e required.
Labels: enhancement, flow:feature.

## In short (for non-technical readers)

An agent that starts another agent session through Micold's MCP tools can today only say which
worktree, which CLI and what first prompt. The web New session dialog also lets a person pick the
permission mode. This feature gives the agent the same choice, plus the model and the reasoning
effort, so a supervising agent can start a read-only Plan session on a cheap model, or a
long-running Auto session at high effort. Leaving the choices out changes nothing. Bypass, which
never asks before acting, is the one choice an agent cannot make by accident: it needs an explicit
confirmation in the same call.

## Terms

- **Session-creating tools**: the MCP tools `create_session` and `create_worktree` (the latter
  creates a session with the worktree).
- **Session parameters**: `model`, `effort`, `permission_mode`, plus the flag `confirm_bypass`.
- **Structured session**: a session run through Claude Code's structured (stream-json) mode; the
  only kind that has a model pick, an effort pick and a permission mode (features 938, 942, 943,
  1554).
- **Stored pick**: the model or effort a session keeps before it first starts, which the first
  launch then applies (features 943, 1554).

## Clarifications

### Decisions made while specifying (agent-resolved)

- Bypass over MCP is refused unless `confirm_bypass: true` is in the same call (the safer option
  chosen by the coordinator; recorded as D1). The web client asks a person to confirm Bypass in a
  dialog; an agent has no dialog, so the confirmation is an explicit argument. The refusal names
  the flag.
- Giving any session parameter makes the session structured, because only a structured session has
  them. Combined with a CLI that has no structured mode, or with an explicit terminal request, the
  call is refused and creates nothing. A call with no parameter keeps today's kind: **#2225** ("Start
  every session in structured mode") changes that default, including for MCP, and this feature
  neither does nor depends on it (FR-012).
- Permission mode, model and effort reach the daemon the way the web client's choices do:
  permission mode in the session's creation, model and effort as the stored picks made before the
  first start. No new daemon wire message.
- The permission mode a session gets when none is named is whatever the creating path gives today
  (and after #2206's creators, Auto for a structured Claude session); this feature adds no new
  default (FR-011).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Pick the permission mode (Priority: P1)

A supervising agent calls `create_session` with `permission_mode` set to one of `auto`, `default`,
`accept_edits`, `plan`. The new session starts in that mode.

**Why this priority**: the permission mode decides whether the new agent stalls or can act; it is
the parameter the web dialog already has.

**Independent Test**: call `create_session` for each mode over the real MCP endpoint; read the
session's mode from the daemon and the launch arguments of the stand-in Claude Code.

**Acceptance Scenarios**:

1. **Given** a structured-capable project, **When** the agent calls `create_session` with
   `permission_mode: "plan"`, **Then** the session exists in Plan mode and the CLI was launched with
   `--permission-mode plan`.
2. **Given** the same, **When** the mode is `accept_edits`, `default` or `auto`, **Then** the
   launch carries `acceptEdits`, no mode override, or `auto` respectively, matching what the web
   dialog's choice launches.
3. **Given** `permission_mode: "bypass"` without `confirm_bypass`, **When** called, **Then** the
   call is refused, names `confirm_bypass`, and no session record exists.
4. **Given** `permission_mode: "bypass"` with `confirm_bypass: true`, **When** called, **Then** the
   session starts in Bypass (`--permission-mode bypassPermissions`).

---

### User Story 2 - Pick the model and the effort (Priority: P1)

The agent passes `model` (a model name the CLI accepts, such as `haiku`) and/or `effort` (`low`,
`medium`, `high`, `xhigh`, `max`). The session starts on them.

**Why this priority**: it is the other half of the request: cost and depth are set by these two.

**Independent Test**: as story 1; the launch arguments carry `--model` and `--effort`.

**Acceptance Scenarios**:

1. **Given** `model: "haiku"`, **When** `create_session` is called, **Then** the session's stored
   model is `haiku` and the launch carries `--model haiku`.
2. **Given** `effort: "high"`, **When** called, **Then** the launch carries `--effort high`, after
   `--model` when both are given.
3. **Given** all three parameters in one call, **When** called, **Then** the daemon received each
   exactly once and the launch carries all three.
4. **Given** `create_worktree` with the parameters, **When** called, **Then** the session created
   with the worktree has them.

---

### User Story 3 - Bad input is refused before anything is created (Priority: P2)

An unknown mode, an unknown effort level, an empty or malformed model, a parameter for a CLI that
has no structured mode, or a parameter with an explicit terminal request is refused with a message
that lists what is accepted; nothing is created, no worktree and no session.

**Why this priority**: an agent corrects itself from the message; a half-created session would
need cleanup.

**Independent Test**: call with each bad input; assert the error text and an unchanged catalog.

**Acceptance Scenarios**:

1. **Given** `permission_mode: "yolo"`, **When** called, **Then** the refusal lists `auto`,
   `default`, `accept_edits`, `plan`, `bypass`.
2. **Given** `effort: "ultra"`, **Then** the refusal lists the accepted levels.
3. **Given** `ai_cli` a CLI without structured mode and any parameter, **Then** the call is
   refused with the structured-mode refusal sentence and nothing is written.
4. **Given** `create_worktree` with a bad parameter, **Then** no worktree is created.

---

### User Story 4 - Omitting everything changes nothing (Priority: P2)

A call with none of the parameters behaves exactly as before this feature: same kind, same mode,
same reply shape.

**Independent Test**: the existing session-creation tests pass unchanged.

**Acceptance Scenarios**:

1. **Given** a call with no session parameter, **When** made, **Then** the session is created as
   today and `confirm_bypass` alone (without `permission_mode: "bypass"`) has no effect.

### Edge Cases

- `confirm_bypass: true` with a mode other than `bypass`: accepted, ignored (an agent may always
  send it).
- `model: "default"` / `effort: "default"`: the CLI's own default, same as the clients' "Default"
  choice; no `--model`/`--effort` is launched.
- A location that already has a session: the existing occupancy refusal comes first (feature 776),
  and no parameter is applied to the existing session.
- The scope policy of the calling session (which sessions it may create) is checked as today; the
  parameters add no new permission except Bypass confirmation.
- The CLI falls back from Auto to Default itself (#2206 FR-009): unchanged; the session reply shows
  the mode the daemon holds.
- Two simultaneous calls for one location: the occupancy rule yields one session; the loser is
  refused as today and its parameters apply to nothing.
- The web client and its browsers are not touched (the dialog already has the mode control).
- A model the CLI later rejects: the same as a model picked in a client, handled by feature 943.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `create_session` and `create_worktree` MUST accept optional `model`, `effort`,
  `permission_mode` and `confirm_bypass`, listed with their accepted values in each tool's schema
  and description.
- **FR-002**: `permission_mode` MUST accept exactly `auto`, `default`, `accept_edits`, `plan`,
  `bypass`; any other value MUST be refused with a message listing them.
- **FR-003**: `effort` MUST accept the levels the clients accept plus `default`; any other value
  MUST be refused with a message listing them.
- **FR-004**: `model` MUST accept a non-blank model name or `default`; blank or malformed names
  MUST be refused as a client's model pick refuses them.
- **FR-005**: `permission_mode: "bypass"` MUST be refused unless `confirm_bypass` is `true`; the
  refusal MUST name `confirm_bypass`.
- **FR-006**: Any session parameter MUST make the created session structured; with a CLI that has
  no structured mode, or an explicit terminal request, the call MUST be refused with the existing
  structured-mode refusal and create nothing.
- **FR-007**: Validation MUST complete before any worktree, session record or process is created;
  a refused call changes nothing.
- **FR-008**: The permission mode MUST reach the daemon as the web client's choice does (in the
  session's creation), and the CLI MUST be launched with the flag that mode gives.
- **FR-009**: Model and effort MUST be applied as the stored picks before the first start, so the
  first launch carries them, the same as a pick made in a client.
- **FR-010**: The tools' reply MUST report the session's resulting permission mode, model and
  effort when any parameter was given.
- **FR-011**: A call without any parameter MUST behave as before; this feature MUST add no default
  of its own.
- **FR-012**: This feature MUST NOT change which kind a call without parameters creates (that is
  #2225) and MUST work whether #2225 has landed or not.
- **FR-013**: Every call with a parameter MUST be written to the MCP audit log with the parameter
  names and values (never the prompt), and a Bypass creation MUST be marked.
- **FR-014**: An end-to-end test MUST create sessions through the MCP endpoint with each parameter
  and assert what the daemon received and the Claude Code launch arguments.

### Key Entities

- **Session parameters**: the four optional call arguments above.
- **Session**: gains no field; its existing mode, model and effort hold the result.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For each of the five permission modes, a session created through MCP launches the
  CLI with the same mode flag the web dialog's choice launches (5 of 5 verified by the e2e).
- **SC-002**: A session created with a model and an effort starts on both: the launch carries each
  exactly once (verified by the e2e).
- **SC-003**: 100% of refused calls (bad value, Bypass unconfirmed, no structured mode) leave zero
  new sessions and zero new worktrees.
- **SC-004**: Every existing MCP session-creation test passes unchanged.

## Out of scope

- Making structured the default for every path (#2225).
- Changing a running session's mode, model or effort through MCP.
- Model or effort choice in the web New session dialog.

## Assumptions

- The stand-in Claude Code in the daemon tests records its launch arguments, so the e2e asserts
  them without a real model.
- The accepted effort levels and the model-name rule are those of the existing client picks
  (features 943, 1554); this feature adds no new level.
- `create_worktree` runs the same session creation as `create_session` and shares its validation.
- Documentation of the MCP tools (tool descriptions and the MCP docs page) is part of the feature.
