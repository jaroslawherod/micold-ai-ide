# Feature Specification: Structured Claude sessions run in Auto permission mode by default

**Feature Branch**: `claude/project-thread-gikhsm`

**Created**: 2026-12-06

**Status**: Closed 2026-12-06 — shipped in PRs #2211, #2214, #2217

**Input**: GitHub issue #2206 "Run structured Claude Code sessions in auto permission mode by
default". jaro: "the claude should run in automode". Claude Code sessions that Micold starts
(structured mode first) should run in Claude Code's **auto** permission mode, so agents do not stall
on permission prompts. Claude Code `-p`/SDK runs start in Manual (`default`) unless
`--permission-mode auto` is passed (since v2.1.302; the daemon image pins 2.1.337). If auto is
unavailable for the account or model, the CLI falls back to Manual itself. Add `auto` as a
permission mode the app sets (launch flag and `set_permission_mode`); new structured sessions default
to Auto, overridable per session (web client mode control, i18n); terminal sessions unchanged; E2E:
kind against the real daemon image asserts the launched command line carries `--permission-mode
auto`. Labels: enhancement, flow:feature.

## In short (for non-technical readers)

A structured Claude session today starts in the CLI's Manual mode: each file edit or command waits
for an Allow click, so an agent left alone stalls on the first prompt. Claude Code has a fourth
mode, **Auto**, in which a safety classifier approves routine work on its own and still blocks risky
actions (force pushes, deploys, merging unapproved pull requests, sending secrets out). This
feature makes Auto a mode Micold understands and makes it the starting mode of every **new**
structured session. The user can pick another mode (Default, Accept edits, Plan, Bypass) when
creating a session and change it later from the session's view, in the web client as well as the
other clients. Sessions that already exist keep the mode they have. Terminal sessions are not
touched. Bypass, which never asks, does not become a default.

## Terms

- **Auto**: Claude Code's `auto` permission mode (CLI name `auto`): a classifier decides each tool
  request; routine ones pass, risky ones are blocked, and when the classifier keeps blocking
  (3 in a row or 20 in total) the request goes to the permission prompt tool, i.e. to the user as
  a permission card (feature 942).
- **Manual**: the CLI's `default` mode, which Micold calls **Default** (feature 942).
- **Fallback**: the CLI starts in Manual by itself when Auto is unavailable (an account or plan
  that disallows it, an administrator's `permissions.disableAutoMode`, or a model that cannot run
  the classifier).
- **Requested mode**: the mode Micold launched or switched the CLI to (a fallback is judged only against a launched or restarted mode, FR-009). **Reported mode**: the mode
  the CLI says it is in (events, feature 942 FR-016).

## Clarifications

### Decisions made while specifying (agent-resolved)

- Sessions persisted before this feature keep their persisted mode, `Default` included; nothing is
  migrated silently (FR-006). Reason: a mode the user never chose must not change under a session
  that is already running or resumable; a user who wants Auto sets it from the mode control.
- The new default is chosen by the creator of a session (web client, the orchestrator's client API,
  daemon-side creators), not by the daemon wire's absent-field default, which stays `Default` so an
  older client's frame means what it always meant (FR-005).
- This **amends feature 942 FR-013** ("Default MUST be the mode of every structured session that
  chose none"): a new structured Claude session that chose none starts in Auto; a session created
  before this feature, and a wire `SessionCreate` that names no mode, stay Default (FR-005, FR-006).
- When the CLI falls back from a requested Auto to Default, the stored and shown mode follow the
  CLI's report (Default: the session really is in Manual), and the fallback is logged once and
  shown to the user (FR-009). Resolved by the orchestrator.
- Auto stays in the permission-prompt-tool configuration: the daemon keeps passing the prompt tool,
  so a request the classifier cannot settle reaches the user (FR-004).
- Bypass is not a default anywhere and keeps its confirmation (feature 942 FR-014).

### Session 2026-12-06

- Clarify scan found no critical ambiguity; no question asked. Left to the plan: where the
  Auto-unavailable notice sits and whether it is dismissible (FR-009), and the exact creators of
  `SessionCreate` (Assumptions).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A new structured session runs unattended in Auto (Priority: P1)

A user starts a structured Claude session from the web client and leaves it working. The session
runs in Auto, so routine edits and commands proceed without a click.

**Why this priority**: the point of the issue; without it nothing else matters.

**Independent Test**: create a structured Claude session through the client API
(`create_session`) without choosing a mode; the CLI is launched with `--permission-mode auto`, and the session's reported and shown mode
is Auto.

**Acceptance Scenarios**:

1. **Given** the New session dialog with a Claude provider and Structured transcript checked, **When**
   the user starts the session without touching the mode control, **Then** the session is created
   in Auto, the mode control of its view shows Auto, and the CLI's command line carries
   `--permission-mode auto`.
2. **Given** a structured session in Auto, **When** Claude asks to use a tool the classifier
   approves, **Then** no permission card appears and the tool runs.
3. **Given** a structured session in Auto, **When** the classifier blocks requests until the CLI
   hands one to the prompt tool, **Then** the usual permission card (feature 942) appears and the
   user's decision is returned to the CLI.
4. **Given** a structured session in Auto, **When** the daemon restarts or the session is resumed,
   **Then** the CLI is launched again with `--permission-mode auto`.

---

### User Story 2 - Choose another mode for one session (Priority: P1)

A user who wants Claude to ask first, or to plan only, picks that when creating the session, and can
change it at any time from the session's view.

**Why this priority**: Auto must be overridable per session (issue); Bypass must stay opt-in.

**Independent Test**: create a session choosing Plan; the launch carries `--permission-mode plan`.
Switch a running Auto session to Default from the session view; the CLI is told, and the shown and
stored mode become Default.

**Acceptance Scenarios**:

1. **Given** the New session dialog (structured), **When** the user opens the mode control, **Then**
   it lists Auto (pre-selected), Default, Accept edits, Plan and Bypass, each with a one-line
   description, in the user's language.
2. **Given** Bypass chosen in the dialog or in the session view, **When** the user confirms, **Then**
   the confirmation names its effect (feature 942 FR-014); without it the mode stays unchanged.
3. **Given** a running structured session, **When** the user changes its mode in the session view,
   **Then** the CLI switches without a restart and without losing the conversation, and the new mode
   is stored and shown to every client attached to the session.
4. **Given** a session whose mode the user set to Default, **When** it is restarted or resumed,
   **Then** the launch carries no `--permission-mode` (feature 938 FR-006a), as before.
5. **Given** the client language is Polish, **When** the user opens the mode control, sees the
   Auto-unavailable notice or a refusal, **Then** every string is Polish; in English, English; no
   string is missing in either (FR-014, FR-017).
6. **Given** the user guide, **When** a reader looks up permission modes, **Then** it describes Auto,
   that it starts new structured sessions, how to pick another mode, the fallback to Manual and
   that existing sessions keep their mode (FR-018).

---

### User Story 3 - Auto is unavailable and the session says so (Priority: P2)

The account, the organisation's settings or the model does not allow Auto. The CLI falls back to
Manual; the user is not left believing the session is unattended.

**Why this priority**: a silent fallback would recreate the stall the feature removes, while the
user thinks the agent is free to run.

**Independent Test**: with a stand-in CLI that reports `default` after being launched with `--permission-mode auto`,
the session's shown mode is Default and a notice names the fallback; with one that refuses
`set_permission_mode auto`, the shown mode is unchanged and the refusal's reason is shown.

**Acceptance Scenarios**:

1. **Given** a session launched in Auto, **When** the CLI reports it started in `default`, **Then**
   the shown mode is Default and the session view shows a notice that Auto is not available and
   the session asks as in Manual.
2. **Given** a running session in Default, **When** the user switches it to Auto and the CLI refuses,
   **Then** the shown and stored mode stay Default and the refusal's reason is shown (feature 942
   FR-017).

---

### User Story 4 - Existing sessions and terminal sessions are unchanged (Priority: P2)

Nothing about a session that already exists, or about a terminal session, changes.

**Why this priority**: safety and trust: a mode must not change under a user.

**Independent Test**: load a catalog recorded before this feature with a structured session in
Default and a terminal session; start the daemon; the structured session is Default and launches
without `--permission-mode`; the terminal session's command line is as before.

**Acceptance Scenarios**:

1. **Given** a structured session persisted in Default, **When** the daemon starts and resumes it,
   **Then** it stays Default and its launch carries no `--permission-mode`.
2. **Given** a terminal Claude session, **When** it is created or launched, **Then** its command
   line has no `--permission-mode` from the app and creating it with a mode other than Default is
   refused as before (feature 942 FR-018).
3. **Given** a daemon that predates this feature and a newer client that creates a session in Auto,
   **When** the peers connect or the create is sent, **Then** the protocol version check or the
   capability gate refuses it and no session is created or mis-read (FR-011).

---

### User Story 5 - Proof against the real daemon image (Priority: P2)

The change ships with an end-to-end test on a throwaway kind cluster that would have caught its
absence.

**Why this priority**: required for every fix and milestone (jaro).

**Independent Test**: run the kind e2e suite; it fails on a build that launches a structured
session without `--permission-mode auto`.

**Acceptance Scenarios**:

1. **Given** the real daemon image in kind, **When** a structured Claude session is created through
   the web client API with no mode chosen, **Then** the process's command line (read from the
   daemon container) carries `--permission-mode auto`, and the session summary reports Auto.
2. **Given** the same cluster, **When** a session is created choosing Default, **Then** the command
   line carries no `--permission-mode`; choosing Plan, it carries `--permission-mode plan`.

### Edge Cases

- **Empty input**: per layer. The daemon wire `SessionCreate` with no mode means Default, unchanged
  (FR-005). The client API `create_session` for a structured Claude session with no mode means
  Auto (the orchestrator is a creator under FR-005); the web client always sends an explicit mode.
- **CLI too old for Auto** (before v2.1.302): it rejects `--permission-mode auto` at argument
  parsing and fails at launch; the session shows the launch failure as any failed launch does.
- **A reported mode name Micold does not set** (`dontAsk`, `manual`, unknown): the session's mode is
  left as it is and the event is logged once (feature 942 FR-016); an `auto` report is no longer in
  that class.
- **Fallback to Manual at launch**: FR-009; the stored mode follows the report (feature 942
  FR-016), so it becomes Default, the fallback is logged once and the user is told.
- **Classifier fallback** (3 blocked in a row, 20 in total): the request goes to the prompt tool and
  shows as a permission card; nothing is auto-approved (FR-004).
- **Concurrency (Principle II)**: two clients change one session's mode at once: the last change the
  CLI accepts wins, and both clients show it; a mode change on one session never affects another.
- **A mode change while a request is pending**: unaffected, as in feature 942 FR-017.
- **Plan approval inside an Auto session**: "Approve and accept edits" sets Accept edits as in
  feature 942 (FR-016); it does not return to Auto.
- **A daemon older than this feature** receiving an Auto create from a newer client: the protocol
  version check or the capability gate (FR-011) refuses it rather than mis-reading the frame.
- **Browser differences (Principle VI)**: the mode control works with keyboard and touch and in
  every supported browser; it is the same component the rest of the client uses (Principle VIII).
- **Auto for a non-Claude provider or a terminal session**: not offered, and refused if sent
  (FR-007).

## Requirements *(mandatory)*

### Functional Requirements

**The mode**

- **FR-001**: Auto MUST be a permission mode of a structured session, beside Default, Accept
  edits, Plan and Bypass: it can be chosen at creation, switched to at any time, persisted,
  carried in the session summary to every client, and shown in the session's view.
- **FR-002**: Launching a structured session whose mode is Auto MUST pass `--permission-mode auto`
  to the CLI, on every launch of it (first start, restart, resume, daemon restart). Default
  still adds no mode flag; Accept edits, Plan and Bypass pass their own names, as before.
- **FR-003**: Switching a running structured session to Auto MUST be a `set_permission_mode`
  control request with mode `auto`, taking effect for the next tool request without a restart and
  without losing the conversation; a refusal by the CLI MUST leave the shown and stored mode
  unchanged and show the CLI's reason (feature 942 FR-017).
- **FR-004**: The prompt tool MUST stay configured on every structured launch, whatever the mode,
  so that a request Auto's classifier hands over reaches the user as a permission card.
  `--allow-dangerously-skip-permissions` stays as it is (so a later switch to Bypass is
  reachable); the allowlist of environment variables a session's process receives (M15) is
  unchanged.
- **FR-005**: The daemon wire's `SessionCreate` that names no mode MUST keep meaning Default (the
  absent value does not change). The creators that choose for the user MUST ask for Auto when the
  session is a structured Claude session: the web client's New session, the orchestrator's client
  API `create_session` (which today passes `PermissionMode::default()` to the daemon), and every
  other client or daemon-side path that creates one without the user naming a mode. This amends
  feature 942 FR-013 (see Clarifications): a new session that chose none starts in Auto, sessions
  created before stay Default.
- **FR-006**: A session persisted before this feature MUST keep its stored mode. No start, upgrade
  or resume MUST rewrite a stored Default to Auto.
- **FR-007**: A terminal session, or a session of a provider that cannot run structured mode, MUST
  NOT carry Auto: creating one in Auto is refused with the sentence feature 942 FR-018 uses, and
  writes no record. Terminal sessions' command lines and tests are unchanged.
- **FR-008**: The CLI's report of the mode `auto` (in its init and status events) MUST map to
  Auto and be followed as any other reported mode (feature 942 FR-016). The reports `dontAsk`,
  `manual` and any unknown name stay mapped to nothing, leave the stored mode unchanged and are
  logged once per session. This replaces the statement in feature 942 research.md R6 that `auto` is a mode
  the app never sets.
- **FR-009**: When a session launched in (or restarted into) Auto is reported by the CLI to be in
  Default, the session's view MUST say that Auto is not available and that the session asks as in
  Manual. The stored and shown mode become Default, following the report (feature 942
  FR-016), and the fallback is logged once per session. A switch to Auto the CLI refuses or answers with `default` is not a fallback: the switch result and the reported mode already show it (the refusal reason is shown, FR-003). After a fallback the session stays Default (later launches carry no `--permission-mode`) until the user switches it to Auto again.
- **FR-010**: Bypass MUST NOT be pre-selected or chosen by any default, and choosing it keeps the
  confirmation naming its effect (feature 942 FR-014).

**Clients and compatibility**

- **FR-011**: The wire's addition of Auto MUST NOT change what any existing mode means on the
  wire or on disk, and a peer that cannot read Auto MUST be refused by the protocol version
  check or the capability gate, not mis-decoded. A stored record without Auto reads exactly as before.
- **FR-012**: The web client's New session dialog MUST offer a mode control for a structured
  session with Auto pre-selected and the other four modes choosable (FR-010 for Bypass), and its
  choice MUST reach the daemon as the created session's mode. The mode control MUST NOT show for a
  terminal session.
- **FR-013**: The web client's session view MUST show the session's mode and let the user change
  it at any time (FR-003), with Bypass behind its confirmation. Every client attached to the
  session MUST see a change.
- **FR-014**: Every user-visible string this feature adds to the web client (the mode names and
  one-line descriptions, the control's label, the Auto-unavailable notice, the refusal text) MUST
  exist in every language the client ships (English and Polish), through the client's i18n, with no
  hard-coded text.

**Tests and docs**

- **FR-015**: The launch arguments of every mode, the report mapping (`auto` to Auto; `dontAsk`
  and unknown to nothing), the wire and stored round trips, the persisted-Default case (FR-006) and
  the terminal case (FR-007) MUST be covered by tests that run without a real CLI, network or
  account (feature 942 FR-019's stand-in CLI), including the fallback report (FR-009) and a refused
  switch (FR-003).
- **FR-016**: An end-to-end test on a throwaway kind cluster with the real daemon image MUST create
  a structured Claude session through the web client API and assert that the launched process's
  command line carries `--permission-mode auto` for a create that names no mode, none for Default and
  `--permission-mode plan` for Plan, and that the session summary reports the mode. It MUST fail
  on a build without this feature. Where a real CLI is not available, a stand-in `claude` that
  records its argv is allowed only as the process being launched, never to stand in for the
  assertion; the real `claude --version` check of the existing probe stays.
- **FR-017**: A web client test MUST cover the mode control (Auto pre-selected, a choice sent, the
  Bypass confirmation, hidden for a terminal session) and both languages' strings.
- **FR-018**: The user guide MUST describe Auto (what the classifier blocks, that it is the starting
  mode of a new structured session, how to pick another, the fallback to Manual and when it
  happens, that existing sessions keep their mode) in the change that makes it user-visible.

### Key Entities

- **Permission mode (extended)**: one of Default, Accept edits, Plan, Auto, Bypass; persisted with
  the session (absent means Default), carried in its summary, mutable for its life, structured
  sessions only.
- **Mode report**: the CLI's statement of its current mode; mapped to a permission mode, or to
  nothing for a name the app does not set.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A new structured Claude session whose user chose no mode starts in Auto in 100% of
  creations through the web client, and the session's view shows Auto.
- **SC-002**: A structured session in Auto completes a task of routine edits and commands with 0
  permission cards raised by routine requests, while a request the classifier hands over still
  raises exactly one card. This is a manual check with a real account and the real classifier,
  recorded in the PR; the stand-in CLI tests only the hand-over path (FR-015).
- **SC-003**: 100% of sessions recorded before this feature keep their stored mode after the
  upgrade (checked on a catalog fixture of each of the four modes that existed before this
  feature).
- **SC-004**: Changing a running session's mode takes effect for the next tool request, with the
  conversation intact, and every attached client shows the change within 2 seconds.
- **SC-005**: Every new string exists in English and Polish; the client's i18n check passes.
- **SC-006**: The end-to-end check on the real daemon image fails on a build that starts new
  sessions without Auto (checked once by removing the behaviour).

## Assumptions

- Claude Code in the daemon image (2.1.337, `Dockerfile.orchestrator`) supports `--permission-mode
  auto` and the `set_permission_mode` control request with `auto`; the plan verifies it on the
  recorded fixtures (feature 942 FR-020) and extends `mode-change.json` with an `auto` case.
- Auto needs a model and plan that allow it; availability is the CLI's to decide and Micold only
  reports what the CLI says (FR-009). A project's `defaultMode: "auto"` in `.claude/settings.json`
  has no effect in Claude Code, so the flag is the mechanism.
- Auto's classifier blocks, by Claude Code's own rules, merges of unapproved pull requests, force
  pushes, production deploys and secret exfiltration; Micold adds no rules of its own on top.
- The web client reaches the daemon through the orchestrator's client API; the plan finds where
  the create request and a mode change cross it and adds the mode to both, and to the session
  summary the web client reads.
- Other clients that create structured sessions (terminal UI, work orders from the orchestrator)
  are found by the plan (`grep` for the creators of `SessionCreate`) and each either takes the
  default of FR-005 or is listed with a reason in the plan.

## Out of scope

- A user-level or per-provider setting for the default mode (the default is Auto; a follow-up may
  add a setting).
- `dontAsk` as a mode the app sets.
- Auto for providers other than Claude Code, and for terminal sessions.
- Changing the prompt tool, Always allow, plan approval or questions (feature 942).
- Migrating existing sessions to Auto, in bulk or on a prompt.
