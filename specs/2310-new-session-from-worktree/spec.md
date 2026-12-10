# Feature Specification: New Session From a Worktree, and a Redesigned Worktree Picker

**Feature Branch**: `claude/project-thread-bn8a5w`

**Created**: 2026-12-09

**Status**: Closed 2026-12-09 — shipped in PRs #2316, #2321, #2324

**Input**: User description: "GitHub issue #2310. jaro: 'I also can't add new session to existing worktree' — 'wait I can but I need to use top left and select it from list' — 'the list also looks bad and should be redesigned'. Approved design (Build A + B as mocked): https://claude.ai/artifact/36ZqzAz415y6J1Cqm3uMS7."

## Terms

- **Worktree row**: a location's row in the sidebar tree (a worktree, or the project root shown as
  *Default*), with its existing *Changes* action.
- **New session dialog**: the dialog that starts a session (features 2061, 2174, 2206).
- **Picker step**: the dialog's first step, where a worktree is chosen (design B).
- **Details step**: the dialog's second step, fixed to one worktree, where the agent, permission
  mode and first prompt are chosen (design A).
- **Live daemon**: a daemon that is online and not stale. Worktrees on any other daemon are
  *offline worktrees*.
- **Unusable worktree**: a worktree whose folder is missing or prunable on disk (the sidebar's
  existing status for it). A *locked* worktree is usable and behaves like a clean one.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Start a session from a worktree row (Priority: P1)

A user looking at a worktree in the sidebar wants a new session in that worktree. Today the only
route is the drawer's New session control and a pick from a flat list below the fold. The worktree
row gets a "New session" (+) action beside *Changes*, which opens the New session dialog already
fixed to that worktree.

**Why this priority**: It is the reported gap ("I can't add new session to existing worktree") and
the shortest path to the common task.

**Independent Test**: With one live daemon and a project with two worktrees, activate the (+)
action on the second worktree's row, accept the defaults and press Start: a session is created in
that worktree and opened.

**Acceptance Scenarios**:

1. **Given** a worktree on a live daemon, **When** the sidebar shows its row, **Then** the row has a
   "New session" action beside *Changes*.
2. **Given** a worktree on an offline or stale daemon, or an unusable worktree (missing or prunable),
   **When** the sidebar shows its row, **Then** the row has no "New session" action; a locked
   worktree's row has it.
3. **Given** a worktree row, **When** the user activates its "New session" action (pointer or
   keyboard), **Then** the dialog opens on the Details step for that worktree, without the Picker step.
4. **Given** the dialog opened from a worktree row, **When** the user presses Start, **Then** the
   session is created in exactly that worktree and the dialog closes.
5. **Given** the keyboard focus is on a worktree row, **When** the user opens the row's actions
   (Shift+F10 or the context-menu key, as for *Changes*), **Then** "New session" is reachable and
   operable with Enter/Space, without a pointer.

---

### User Story 2 - Details step that fits without scrolling (Priority: P1)

The Details step shows a header naming project / worktree, branch and daemon with a "Change" link;
the agent as one segmented row (Claude Code / Codex / Terminal, as the daemon offers); the
permission mode as a dropdown with its hint (Bypass still asks for confirmation); an optional First
prompt for every agent session; and Cancel / Start.

**Why this priority**: The cramped radio stack is half of the complaint; the +-action and the picker
both end here.

**Independent Test**: Open the dialog on a worktree at a 1280x720 viewport: every control is
visible with no scrolling, the agent row selects one agent, and the mode dropdown shows the hint of
the chosen mode.

**Acceptance Scenarios**:

1. **Given** the Details step, **Then** its header names project / worktree, the branch and the
   daemon.
2. **Given** the Details step, **When** the user activates "Change", **Then** the Picker step shows
   with the current worktree selected.
3. **Given** a daemon that offers Claude Code and Codex, **Then** the agent row offers those and
   Terminal as one segmented choice with the daemon's default selected (feature 2174 FR-010), and
   Start stays disabled until the daemon's providers and settings have answered.
4. **Given** a structured-capable agent is selected, **Then** the permission mode dropdown is shown
   with Auto selected and its hint visible; choosing Bypass asks for confirmation and leaves the mode
   unchanged if declined (feature 2206 FR-012).
5. **Given** Terminal is selected, **Then** the permission mode and First prompt are not offered.
6. **Given** an agent is selected, **Then** a First prompt field is offered, optional and empty
   unless the worktree was just created with a prompt template (feature 1161); a blank prompt is sent
   as no prompt.

---

### User Story 3 - Pick a worktree from New session (Priority: P2)

From the drawer's New session control the dialog opens on a Picker step: a search box (project,
worktree or branch), a Recent group on top holding the selected or open session's worktree
(preselected), then worktrees grouped by project, each group showing the daemon name and each row
showing worktree name, branch and session count. Worktrees on offline daemons are left out;
unusable worktrees are listed with their status but cannot be selected. A
"+ New worktree…" link starts the existing new-worktree flow. Next moves to the Details step with the
worktree fixed. Arrows move the selection, Enter is Next.

**Why this priority**: Fixes "the list also looks bad"; the P1 stories already remove the need for
the picker in the common case.

**Independent Test**: Open New session from the drawer, type part of a branch name, press the Down
arrow and Enter: the Details step shows the matching worktree.

**Acceptance Scenarios**:

1. **Given** a selected worktree, **When** the dialog opens from the drawer, **Then** the Picker
   step shows it under Recent, preselected; with none selected the open session's worktree is used.
   With neither, there is no Recent group and the first live, usable worktree is preselected. The
   Recent row is not repeated under its project. When the selected worktree is unusable (missing or
   prunable), it is still listed in Recent with its status, not selectable and not preselected: the
   open session's worktree is tried next, then the first live, usable worktree; the unusable one stays in Recent, and the
   fallback-preselected row stays under its project group. With no usable
   worktree at all, nothing is preselected and Next is disabled with the no-daemon / no-worktree
   message.
2. **Given** worktrees in two projects, **Then** each project is a group with its daemon name, and
   each row shows worktree name, branch and the number of sessions in it.
3. **Given** a query, **Then** only rows whose project, worktree or branch contain it
   (case-insensitive) remain; a selected row that is still available stays listed so Next goes where
   the user sees; with no match, "no match" is shown.
4. **Given** the picker, **When** the user presses Down / Up, **Then** the selection moves through
   the visible rows; **When** Enter, **Then** the Details step opens for the selected row.
5. **Given** a daemon that went offline, **Then** its worktrees are not listed, except that the
   selected row stays pinned (scenario 7); **Given** no live daemon, **Then** the dialog says so and
   Next is disabled.
6. **Given** the picker, **When** the user activates "+ New worktree…", **Then** the dialog closes
   and the new-worktree flow for the selected (or only) project opens.
7. **Given** the selected worktree's daemon goes offline, or the worktree is deleted, while the
   Picker step is open, **Then** the selection stays pinned and shown with an "unavailable" message,
   Next is disabled, and picking another available row re-enables it; Enter does nothing while the pinned row is the selection. The pinned row keeps its
   place, arrow navigation skips it, and it is dropped once the user picks another row. This rule
   wins over scenarios 3 and 5.
8. **Given** an unusable worktree (missing or prunable), **Then** the picker lists it with its
   status, and it cannot be selected or reached by Next.

---

### Edge Cases

- The worktree's daemon goes offline while the Details step is open: the dialog says the worktree is
  unavailable and Start is disabled, as today.
- The worktree is deleted while the dialog is open: same.
- The same on the Picker step: the selection stays pinned, the unavailable message shows and Next is
  disabled until another worktree is picked, as today.
- A worktree missing or prunable on disk: no (+) on its row; the picker lists it with its status,
  not selectable. A locked worktree behaves like a clean one.
- No selected worktree and no open session: the picker has no Recent group and preselects the first
  live, usable worktree.
- The selected or open-session worktree is unusable: it is listed in Recent with its status, not
  selectable, and preselection falls back to the open session's worktree, then the first live,
  usable worktree; with none usable, Next is disabled with the no-daemon / no-worktree message.
- A worktree just created by the new-worktree flow is not in the feed yet: the dialog shows the
  waiting message and opens on its Details step when it arrives (feature 2061 behaviour kept).
- A start fails (refusal): the translated failure shows on the Details step, the form stays open and
  editable (feature 2061 FR-001).
- Start in flight: Cancel, Change and closing are disabled, so the new session is not dropped.
- Two windows / sessions starting in the same worktree concurrently: each creates its own session;
  the dialog creates nothing until Start (Principle II).
- Project root ("Default") rows: offer the same action and the dialog names the project root.
- Daemon offers no providers: the agent row holds Terminal only.
- Narrow (phone-width) viewports and Safari/Firefox: the segmented row and dropdown work with touch
  and keyboard, and the dialog scrolls rather than clips (Principle VI).
- Very long project / worktree / branch names truncate with the full text available as the row's
  accessible label.
- A large number of worktrees: the picker list scrolls within the dialog; the search box and
  footer stay visible.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every usable worktree row (including the project root's Default row) on a live daemon
  MUST show a "New session" action beside *Changes*; rows on other daemons and rows of unusable
  (missing or prunable) worktrees MUST NOT. A locked worktree counts as usable.
- **FR-002**: The action MUST be reachable from the focused worktree row with Shift+F10 or the
  context-menu key, like *Changes*, operable with Enter/Space once focused, and have an accessible
  name that includes the worktree.
- **FR-003**: Activating it MUST open the dialog on the Details step for that worktree, skipping
  the Picker step.
- **FR-004**: The dialog opened from the drawer MUST open on the Picker step.
- **FR-005**: The Picker step MUST offer a search box matching project, worktree or branch name,
  case-insensitively.
- **FR-006**: The Picker step MUST show a Recent group first with the selected worktree, else the
  open session's, preselected; with neither, the group MUST be omitted and the first live, usable
  worktree preselected. A Recent worktree that is unusable MUST be listed with its status, not
  selectable and not preselected; preselection then falls back to the open session's worktree, then
  the first live, usable worktree (which stays under its project group), and with none usable Next MUST be disabled with the no-daemon /
  no-worktree message. Remaining worktrees MUST be grouped by project, the group showing the daemon
  name; the Recent worktree MUST NOT be repeated under its project.
- **FR-007**: Each picker row MUST show the worktree name, its branch and its session count; an
  unusable worktree's row MUST also show its status and MUST NOT be selectable.
- **FR-008**: Worktrees on offline or stale daemons MUST NOT be listed, with one exception: the
  already selected row MUST stay pinned when its daemon goes offline or it is deleted, shown as
  unavailable with Next disabled until another worktree is picked (Enter does nothing meanwhile); the pinned row keeps its place,
  arrow keys skip it, and it is dropped once another row is picked. This wins over the search rule
  that keeps the selected row listed.
- **FR-009**: The Picker step MUST offer "+ New worktree…", starting the existing new-worktree flow.
- **FR-010**: Next (button, or Enter in the picker) MUST open the Details step for the selected
  worktree; arrow keys MUST move the selection through the visible, selectable rows, in display order (Recent
  first).
- **FR-011**: The Details step MUST show a header with project / worktree, branch and daemon, and a
  "Change" link that returns to the Picker step with the current worktree selected.
- **FR-012**: The Details step MUST offer the agent as one segmented row (the daemon's providers,
  then Terminal), preselecting the daemon's default provider when offered, else Terminal; Start MUST
  wait until the daemon's providers and settings answered (feature 2174 FR-010).
- **FR-013**: For an agent that runs structured, the Details step MUST offer the permission mode as
  a dropdown showing the selected mode's hint, Auto preselected and always sent; choosing Bypass MUST
  ask for confirmation first (feature 2206 FR-012).
- **FR-014**: For every agent (not Terminal) the Details step MUST offer an optional First prompt;
  a non-blank prompt MUST be sent with the session, a blank one MUST NOT. A worktree just created
  with a prompt template keeps its prefilled prompt (feature 1161).
- **FR-015**: The Details step MUST fit, with all controls and Cancel / Start visible, at 1280x720
  without scrolling.
- **FR-016**: Start MUST create exactly one session in the fixed worktree with the chosen agent,
  mode and prompt, and open it; a refusal MUST be shown translated with the form kept.
- **FR-017**: All new strings MUST be translated through the i18n catalogue in every shipped locale;
  all colours MUST render correctly in light and dark themes.

### Key Entities

- **Worktree choice**: a location with its project, daemon, branch and session count; listed in the
  picker only when its daemon is live.
- **Dialog step**: Picker or Details; the entry point decides the first one.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A session in an existing worktree starts in two interactions from its row (activate
  (+), Start), against five or more today.
- **SC-002**: At 1280x720 the Details step needs no scroll.
- **SC-003**: From the picker, a worktree is found by typing at most its branch name and Enter, with
  no pointer.
- **SC-004**: A user can start a session in a chosen worktree from its row with no further worktree choice, and from
  the picker, with the worktree as the only choice made before the Details step.

## Assumptions

- The mock in the approved artifact is the visual reference; theme tokens decide colours.
- "Session count" counts the worktree's sessions in the snapshot the sidebar already holds.
- "Recent" holds one worktree (selected, else open session's); no history store is added.
- "+ New worktree…" reuses the existing new-worktree dialog and its project selection; it needs no
  new daemon API.
- No daemon or protocol change is needed: sessions are created exactly as today (the existing
  session-creation call).
- Colours come from the app's theme tokens, as everywhere else.
- Automated coverage (end to end and unit) is decided in the plan.
- The Details step's agent list is the daemon's providers plus Terminal, as today; "Claude Code /
  Codex" are display names for those providers if the catalogue has them, else the provider id.

## Out of Scope

- Changing what a session is, how it starts, or any daemon / protocol behaviour.
- A (+) action on non-worktree rows (projects, sessions, orphan or invalid folders).
- Recent-worktree history across sessions of use.
- Redesigning the New worktree dialog.
- Native (non-web) clients beyond what the shared component already gives.
