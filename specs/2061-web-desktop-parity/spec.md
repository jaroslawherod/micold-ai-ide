# Feature Specification: Web client replaces the desktop app (feature parity)

**Feature Branch**: `claude/project-thread-d4uyd2`

**Created**: 2026-12-01

**Status**: Closed 2026-12-05 — shipped in PRs #2062, #2063, #2064, #2065, #2066, #2067, #2068, #2069, #2070, #2073, #2076, #2078, #2084, #2085, #2087, #2092, #2095, #2101, #2104, #2105, #2107, #2108, #2111, #2112, #2113, #2114, #2118, #2124, #2125, #2127, #2132, #2133, #2134, #2135, #2137, #2140, #2143, #2147, #2150, #2152, #2155, #2156, #2164, #2165, #2166, #2171, #2172, and the close-out PR

**Input**: Epic #2061. "The React/Expo web client (apps/client, packages/protocol) must become the full
replacement for the removed iced desktop app (removed in #2048 / #1959). Today the web client is
read-only (lists sessions, snapshot content); it cannot create, send to or end sessions. i18n is
required."

## Background

The iced desktop app (`crates/micold-client`, removed at `f2deb55`) let a user manage projects and
worktrees, start agent and terminal sessions, drive them through a live terminal or a structured
transcript, review diffs and configure daemons. The web client (#1735, #1726, #1732) signs in to the
orchestrator, lists daemons and sessions and shows a one-off snapshot of a session's structured
content. The client API (`/api/ws`) has read requests only and refuses terminal output
(`terminal_not_supported`). This epic closes the gap in four milestones; the issue #2061 holds the
full desktop inventory with the desktop spec numbers each item came from.

## Clarifications

None yet.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Start, drive and end a session from the browser (Priority: P1, milestones M1-M2)

A signed-in user picks a project location on a connected daemon, starts an agent session (any
provider the daemon offers) or a regular terminal, types into its live terminal, sees the output as
it is produced, and ends the session when done. This is the minimum that lets the web client be used
instead of the desktop app.

**Why this priority**: Without it the web client cannot do any work; every later milestone builds on
a session the user can open and drive.

**Independent Test**: Against a real daemon reached through the orchestrator, start a regular
terminal session from the web client, run `echo hello`, see `hello` in the terminal, end the
session, and see it leave the session list. No other milestone is needed.

**Acceptance Scenarios**:

1. **Given** a signed-in user and an online daemon with a project, **When** the user chooses "New
   session", a location, and a kind (a provider or "Terminal"), **Then** a session starts on that
   daemon, appears in the session list within 2 s and opens in the main view.
2. **Given** an open terminal session, **When** the user types a command and presses Enter, **Then**
   the keystrokes reach the session and its output appears in the terminal as it is produced, with
   colours and cursor movement rendered as the session emitted them.
3. **Given** an open session with earlier output, **When** the user opens it (or reloads the page),
   **Then** the terminal shows the session's retained scrollback, then continues live.
4. **Given** an open session, **When** the user resizes the browser window, **Then** the session is
   told the new size and full-screen programs redraw to fit.
5. **Given** an open session, **When** the user pastes text, **Then** the text reaches the session as
   one paste (bracketed when the session asked for it).
6. **Given** a running session, **When** the user chooses "End session" and confirms, **Then** the
   session stops on the daemon and leaves the session list; cancelling the confirmation leaves it
   running.
7. **Given** two sessions started from the web client, **When** the user switches between them,
   **Then** each shows its own output and input goes only to the shown session.
8. **Given** a user whose locale is Polish, **When** they use any M1-M2 screen, **Then** every label,
   confirmation and error is shown in Polish.

---

### User Story 2 - Manage projects and worktrees (Priority: P2, milestones M4a-M4c)

The user adds and forgets projects, sees each project's worktrees with their state, PR/CI status and
issue links, and creates a worktree from a new branch, an existing branch, a GitHub issue or a Jira
ticket, then starts a session in it.

**Why this priority**: Worktree-per-task is the product's core workflow (Principle III); after M1-M2 a
user can only start sessions in locations that already exist.

**Independent Test**: Add a git repository as a project, create a worktree on a new branch, see it
in the sidebar with its state icon, start a session in it, forget the project.

**Acceptance Scenarios**:

1. **Given** a daemon, **When** the user adds a repository path as a project, **Then** the project
   and its worktrees appear in the sidebar.
2. **Given** a project, **When** the user creates a worktree from a new branch, an existing branch
   (typeahead), a GitHub issue or a Jira ticket, **Then** the worktree is created on the daemon,
   linked to its branch or issue, and listed.
3. **Given** a worktree with an open PR, **When** the user views the sidebar or overview, **Then** the
   PR number, CI status and issue reference are shown.
4. **Given** a project, **When** the user forgets it and confirms, **Then** it leaves the list and no
   files on disk are removed; its running sessions stop, and the confirmation says so (desktop
   behaviour, plan.md *M4 plan*).

---

### User Story 3 - Work with structured agent sessions (Priority: P3, milestone M3; planned 2026-12-01)

The user follows an agent session as a live structured transcript, writes prompts in a composer with
attachments, answers permission prompts, switches effort, and sees usage, subagents and attention
signals.

**Why this priority**: It is the richer way to drive agents; the live terminal of M1-M2 already makes
agents usable.

**Independent Test**: Start a structured agent session, send a prompt with an attached file, approve
a permission prompt, and see the reply stream into the transcript.

**Acceptance Scenarios**:

1. **Given** a structured session, **When** the agent produces output, **Then** the transcript
   updates live, with rich rendering, without a reload.
2. **Given** a pending permission prompt, **When** the user answers it, **Then** the agent continues
   with that answer and the prompt is marked answered.
3. **Given** a session that needs the user's attention, **When** the user is elsewhere in the app,
   **Then** the session is flagged in the attention list and a notification is shown if the user
   allowed them.

---

### User Story 4 - Review changes, navigate fast, configure daemons (PROVISIONAL, Priority: P4, milestone M5)

The user reviews a worktree's diff and its PR comments, replies and marks files reviewed; moves
around with keyboard navigation, a quick switcher and back/forward; and edits daemon, provider and
orchestrator settings.

**Why this priority**: These complete parity; each is useful but none blocks daily work once M1-M4
exist.

**Independent Test**: Open a worktree's review tab, comment on a changed line, reply to a PR
comment, then jump to another session with the quick switcher.

**Acceptance Scenarios**:

1. **Given** a worktree with changes, **When** the user opens its review, **Then** the file tree and
   diff are shown and a line comment can be added and marked reviewed.
2. **Given** any screen, **When** the user opens the quick switcher and types part of a name,
   **Then** matching sessions and worktrees are listed and Enter opens the chosen one.
3. **Given** daemon settings, **When** the user changes a setting and saves, **Then** the daemon uses
   the new value and the page shows it after a reload.

### Edge Cases

- **Empty**: a daemon with no projects offers "New session" only after a project exists (M4) or in a
  project the daemon already has (M1-M2); the new-session form with no online daemon explains why it is
  disabled. Sending empty input is allowed (Enter alone reaches the terminal).
- **Failure**: the daemon refuses to start a session (provider missing, location gone): the form
  stays open and shows the daemon's reason, translated. A session that exits on its own shows "ended"
  with its exit status and accepts no more input. Ending a session that already ended succeeds
  quietly.
- **Connection lost** mid-session: input is not silently dropped; the terminal shows it is
  disconnected and refuses typing until the connection returns, then catches up on output missed in
  between (or shows a marker that output was skipped when the daemon no longer holds it).
- **Concurrency (Principle II)**: two browser tabs (or two users) on one session both see live output;
  input from either reaches the session. Ending it in one tab ends it in the other, which shows
  "ended". Many sessions on one page: output of a session not shown does not slow the shown one.
- **Authorization**: a user without access to a daemon cannot create, write to or end its sessions;
  the orchestrator refuses and the client shows it.
- **Large output**: a burst of several MB of output does not freeze the page; scrollback is capped
  and the cap is stated.
- **Browsers (Principle VI)**: Chromium, Firefox and WebKit behave the same for typing, paste,
  copy, IME composition and resize; differences in clipboard permissions are handled with a
  translated message.

## Requirements *(mandatory)*

### Functional Requirements

M1-M2 - drive sessions:

- **FR-001**: Users MUST be able to start a session on an online daemon in a chosen project location,
  choosing a kind among the agent providers that daemon offers and "Terminal".
- **FR-002**: A started session MUST appear in every connected client's session list without a
  reload.
- **FR-003**: The client MUST show a session's terminal output live, rendering the terminal escape
  sequences the desktop app rendered (colour, cursor movement, alternate screen).
- **FR-004**: The client MUST send the user's keystrokes, paste and terminal size to the shown
  session, and to no other session.
- **FR-005**: Opening a session MUST first show the output the daemon retains for it, then live
  output, with no output byte shown twice and none missing between the two, defined by stream position (FR-012).
- **FR-006**: Users MUST be able to end a session after a confirmation; the session MUST stop on the
  daemon and leave every client's list.
- **FR-007**: A session that ends by itself MUST be shown as ended, with its exit status, and MUST
  NOT accept input.
- **FR-008**: The orchestrator MUST refuse create, input and end requests for a daemon the signed-in
  user may not use, and the client MUST show the refusal.
- **FR-009**: While the connection is down the client MUST show the session as disconnected and
  MUST NOT accept input; on reconnect it MUST catch up or mark the gap (Edge Cases).
- **FR-010**: Every user-visible string added by this epic MUST come from the client's translation
  catalog, present in every shipped locale (today English and Polish).
- **FR-011**: The new client API requests MUST be defined once, in one versioned contract shared by
  the client and the orchestrator (the extension of `specs/1732-client-ws-api/contracts/ws-protocol.md`).
- **FR-012**: The orchestrator MUST offer a terminal output stream on the client API. This supersedes
  the `terminal_not_supported` refusal of `specs/1732-client-ws-api/contracts/ws-protocol.md` (line
  30) for terminal sessions: the refusal MUST be removed for the new stream, and the 1732 contract
  amended in the same change. Every output chunk carries a stream position P, the byte offset of its
  first byte in the session's output since start (a monotonically increasing integer). A client
  opens the stream with an optional resume position: given none it receives the retained scrollback
  then live output; given position R it receives output from R. If the daemon no longer retains R,
  the stream starts at the oldest retained position and says so with a gap marker carrying the
  skipped range. Replay of retained output up to P followed by live output from P (the next
  unseen byte) delivers each byte exactly once.
- **FR-013**: Session rename (name and untitled labels) MUST be available in US1 (milestone M2; #2061 inventory M1).

M3 to M5 (provisional until each milestone's own spec pass; detailed in each milestone's own spec pass when it starts):

- **FR-020**: Users MUST be able to add, list and forget projects, and create worktrees from a new
  branch, an existing branch, a GitHub issue or a Jira ticket (User Story 2).
- **FR-021**: The sidebar and overview MUST show each worktree's state, PR, CI and issue status
  (User Story 2).
- **FR-030**: Structured agent sessions MUST stream live into a transcript with a prompt composer,
  attachments, permission prompts, effort switch, usage and attention signals (User Story 3).
- **FR-040**: Users MUST be able to review a worktree's diff and PR comments, navigate by keyboard,
  quick switcher and back/forward, and edit daemon, provider and orchestrator settings
  (User Story 4).

### Key Entities

- **Session**: lives on a daemon in a project location; has a kind (provider or terminal), a name, a
  state (running, idle, ended with exit status) and a retained output buffer.
- **Terminal stream**: a session's ordered output, with a position a client resumes from.
- **Session input**: keystrokes, paste or a resize from one client for one session.
- **Project / location / worktree**: as in the existing snapshot (`daemon`, `project`, `location`).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user can start a terminal session, run a command and see its output, and end the
  session, entirely in the browser, in under 30 s, on Chromium, Firefox and WebKit.
- **SC-002**: Keystroke-to-echo time stays under 100 ms at the 95th percentile, measured by an
  end-to-end Playwright test that types 200 characters one at a time into a terminal session
  (a local `cat`-style echo program) against a real daemon and orchestrator on one machine
  (loopback network, no throttling), timing key dispatch to the echoed character in the terminal
  DOM, in each of the three browsers.
- **SC-003**: A full-screen program (an editor, `htop`) renders and redraws correctly after a window
  resize in all three browsers.
- **SC-004**: With a marker stream (a session printing numbered fixed-width records, one per
  position range, while the client attaches mid-stream and again after a forced reconnect), the
  records the client displays are exactly the contiguous sequence from the first retained position:
  none repeated, none missing (a gap marker is the only allowed hole), in 100% of end-to-end runs.
- **SC-005**: Every US1 (M1-M2) screen shows no untranslated string in the test pseudo-locale: a locale
  generated from the English catalog by mapping every message to a visibly marked form (for
  example, each message wrapped in brackets with accented letters), so any string not read from
  the catalog appears unmarked and fails an end-to-end check that walks every US1 screen. The catalog
  check also fails when a key is missing from any shipped locale.
- **SC-006**: After M5, every item in the #2061 inventory (the Inventory by milestone section) is
  either delivered in the web client or listed as dropped with jaro's sign-off (assumed
  permitted: dropping a desktop item needs that sign-off, recorded in the ledger). The line by
  line result is plan.md *M5g4: SC-006 sign-off*; add a daemon by enrollment moved to #1729 (D15).

## Inventory by milestone (from #2061; US2-US4 are provisional)

Checkable against the issue body; each line is an inventory item and must end as delivered or
dropped (SC-006).

- **M1-M2**: create session (providers, terminal); live terminal (stream, keys, paste, resize,
  scrollback on attach); send prompt/text input; end with confirmation; several sessions and
  switching; session names, untitled labels and rename; errors and lost connection, i18n'd.
- **M4**: add/list/forget projects; create worktree (new branch, existing branch typeahead, GitHub
  issue, Jira ticket, worktree parent); sidebar (state icons, groups, filter, stable order, hide
  agent worktrees, refresh, copy name, tooltips); start/env-include scripts and sandbox project
  setup; PR/CI status, issue references, Jira status; overview of worktrees and cards.
- **M3**: structured transcript (rich rendering, selection, raw events); prompt composer
  (large editor, attachments/drop, default template); permission prompts, commands fallback,
  effort switch; usage, subagents, spawn tree, plan usage; attention, notifications, attention
  list.
- **M5**: diff/changes review, PR review comments and replies, review tab and drawer, file tree,
  reviewed marks; navigation (keyboard, quick switcher, back/forward, breadcrumb, status bar,
  session header); settings (daemon, providers, orchestrator config, GitHub API base, container
  name); daemon connection management (add, remove, reconnect daemons); terminal extras (clickable
  links, split panes, drop/paste paths).

## Out of Scope

- Native iOS and Android targets (the client stays web-only for this epic).
- Packaging and installers (desktop `.app`, Windows installer), the docs site.
- New features the desktop app never had.
- Changes to how daemons run sessions (sandbox, Kubernetes, SSH runtimes): the web client uses them
  as they are.

## Assumptions

- The daemon already supports creating, writing to, resizing and ending sessions (the desktop app
  used them); M1 exposes them through the orchestrator to the web client rather than adding them.
- The terminal renderer is an existing browser terminal library; which one and its version is a plan
  decision, checked against the latest npm release.
- Any signed-in user allowed to see a daemon may drive its sessions; finer roles are not in scope.
- English and Polish are the shipped locales; a new locale needs no code change.
