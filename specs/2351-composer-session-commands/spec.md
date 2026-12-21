# Feature Specification: Web composer lists the session's own commands

**Feature Branch**: `fix/2351_web-client-typing-in-the-composer-lists-a-fixed`

**Created**: 2026-12-11

**Status**: Draft

**Input**: GitHub issue #2351, "Web client: typing / in the composer lists a fixed set of commands,
not the session's available skills". Switched from the bug flow: the daemon already knows each
session's command list (spec 943), but nothing carries it to the web client, so the fix needs a new
message from the daemon to the web client (bug ledger
`specs/quick/2026-12-11-2351-composer-session-commands.autopilot.md`, gitignored).

## Context

In the web client composer, typing `/` opens a command palette that lists a fixed set of built-in
commands (`clear`, `compact`, `context`, `init`, `usage`, and the terminal-only `config`, `mcp`,
`agents`, `login`, `logout`). Spec 2061 (plan *M6b*) chose that fixed list on purpose, because the
web client had no way to learn a session's own list. The desktop app already shows each session's
own list (spec 943): the daemon builds it from what the session's Claude Code reports when it starts
and whenever it reports again. This feature brings that list to the web composer.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Pick a session skill from the `/` menu (Priority: P1)

The owner opens a session in the web client and types `/` in the composer. The menu lists the
commands and skills that session's Claude Code has: its built-in commands and the project, user and
plugin skills and custom commands, each with its description where the session gives one. Typing
more letters narrows the list to the entries whose name (or alias) starts with what was typed. The
owner picks `speckit-autopilot`, the composer holds `/speckit-autopilot ` exactly as if typed, and
the owner adds arguments and sends it.

**Why this priority**: This is the issue: skills the session has are not discoverable or pickable in
the web client today.

**Independent Test**: Give a session a reported list with the skills `speckit-autopilot` and
`orchestrator-bot`, type `/` then `/spe` in its composer, and check the menu rows; pick one and send.

**Acceptance Scenarios**:

1. **Given** a session whose Claude Code reported the skills `speckit-autopilot` and
   `orchestrator-bot` among its commands, **When** the owner types `/` in that session's composer,
   **Then** the menu lists both skills, with their descriptions, alongside the session's other
   commands.
2. **Given** the same session, **When** the owner types `/spe`, **Then** the menu lists
   `speckit-autopilot` and no entry whose name and aliases all fail to start with `spe`.
3. **Given** the menu shows `speckit-autopilot`, **When** the owner picks it (pointer or keyboard),
   **Then** the draft becomes `/speckit-autopilot ` (slash, name, one space) and the menu closes.
4. **Given** the draft `/speckit-autopilot #2351`, **When** the owner sends it, **Then** the session
   receives the message `/speckit-autopilot #2351` as text, unchanged.
5. **Given** a session whose Claude Code itself marks a command `foo` as terminal-only (it is not one
   of the fixed list's terminal-only commands), **When** the owner types `/fo`, **Then** the row for
   `foo` shows the terminal-only marking with a reason in the client's language (English or Polish).
6. **Given** a session that reported a skill and a custom command both named `review`, **When** the
   owner types `/rev`, **Then** the menu shows two `review` rows, each showing its kind.

---

### User Story 2 - Fall back to the fixed list (Priority: P1)

A session whose Claude Code has not reported a list yet (it is still starting, or it never reported
one) still offers the commands the web composer offers today, so nothing that works now stops
working.

**Why this priority**: The issue requires the current built-in commands to keep working and the
fixed list to stay as the fallback.

**Independent Test**: Open a session with no reported list and type `/`; the menu shows the fixed
list exactly as before this feature.

**Acceptance Scenarios**:

1. **Given** a session that has reported no command list, **When** the owner types `/`, **Then** the
   menu shows the fixed list (today's rows, in today's order).
2. **Given** a session showing the fixed list, **When** it reports its list, **Then** the menu (open
   or next opened) shows the reported list instead, without reopening the session.
3. **Given** a web client connected to a daemon that does not send command lists (an older daemon),
   **When** the owner types `/`, **Then** the menu shows the fixed list and nothing errors.

---

### User Story 3 - The list follows the session (Priority: P2)

Each session has its own list: two sessions in different worktrees, or on different CLIs, show
different menus. When a session reports a new list (for example after its Claude Code restarts with
other skills), the menu of that session shows the new list.

**Why this priority**: Without it a stale or another session's list misleads the owner, but the P1
stories already deliver discovery for the common case.

**Independent Test**: Open two sessions with different reported lists and compare their menus; make
one report a new list and check its menu changes while the other's does not.

**Acceptance Scenarios**:

1. **Given** session A reported skill `a-skill` and session B reported skill `b-skill`, **When** the
   owner types `/` in each, **Then** A's menu lists `a-skill` and not `b-skill`, and B's the reverse.
2. **Given** session A's menu lists `old-skill`, **When** A reports a new list with `new-skill` and
   without `old-skill`, **Then** A's menu lists `new-skill` and not `old-skill`.
3. **Given** the owner reopens a session's transcript (page reload, reconnect), **When** they type
   `/`, **Then** the menu shows the session's latest reported list, not the fixed list.

### Edge Cases

- **Commands the app handles itself** (`model`, `effort`, `shortcuts`): stay out of the web menu, as
  spec 2061 *M6b* decided, even when the session's list contains them.
- **Terminal-only commands**: keep their terminal-only marking and reason in the menu, and picking or
  sending one is refused with that reason as today, whether it comes from the fixed list or from the
  session's list (including commands the session itself reports as terminal-only).
- **Entries without a description**: a list known only by names (the session's start reported names
  but no details) shows the names without descriptions.
- **Aliases**: an entry is found by typing the start of its name or of one of its aliases, as today.
- **Name clash**: a skill and a custom command with the same name are both listed, each row showing
  its kind (FR-006); picking either inserts the same `/<name> `, and Claude Code decides which runs.
- **Long lists**: a session with many skills (dozens) lists them all; the menu scrolls and keyboard
  selection keeps the selected row visible.
- **No match**: typing a prefix no entry starts with shows an empty menu, as today; the draft can
  still be sent as typed.
- **List changes while the menu is open**: the rows update; the selection moves to the first row if
  the selected entry is gone.
- **Browsers**: keyboard selection, scrolling of a long list and the localized terminal-only reason
  behave the same on Chromium, Firefox and Safari; typing `/` during input-method (IME) composition
  opens the menu only once the composed text is committed, as today.
- **Session ends or restarts without a new report**: the menu keeps the last list the session's
  history holds; with none, the fixed list.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The daemon MUST deliver to the web client, for each open session transcript, the
  session's command list as the daemon holds it (spec 943 FR-009), such that the client can tell the
  session's own list from the fallback (FR-005).
- **FR-002**: The daemon MUST deliver the list when a transcript is opened, and again whenever the
  session's list changes (a new report from the session), without the owner reopening anything.
- **FR-003**: Each delivered entry MUST carry the command's name, its kind (skill, custom command,
  built-in command, app-handled), its description and argument hint when known, its aliases, and, for
  a terminal-only command, which reason applies: one of the known terminal-only commands (`config`,
  `mcp`, `agents`, `login`, `logout`), or "marked terminal-only by the session's Claude Code". It
  carries the reason's identity, not its text.
- **FR-004**: The web composer's `/` menu MUST list the entries of that session's latest delivered
  list, leaving out app-handled commands (`model`, `effort`, `shortcuts`).
- **FR-005**: When no list has been delivered for the session, or the delivered list is the fallback,
  the menu MUST show the fixed list the web composer shows today.
- **FR-006**: Each menu row MUST show the command's name, its kind (a group heading or a per-row
  label) and, when known, its description; a terminal-only row MUST keep today's terminal-only marking
  and show its reason in the client's language, including a command marked terminal-only by the
  session (a generic "only in Claude Code's terminal" reason) (constitution V: every user-visible
  string goes through the i18n layer).
- **FR-007**: Typing after `/` MUST narrow the rows to the entries whose name or an alias starts with
  the typed text, ignoring case.
- **FR-008**: Rows of a session list MUST be grouped by kind (skills, then custom commands, then
  built-in commands) and alphabetical within each group, before and after narrowing; the fixed list
  keeps its current order. This deliberately keeps the web's prefix matching (FR-007) and does not
  adopt the desktop palette's contains-matching and ranking (spec 943 FR-008).
- **FR-009**: Picking a row MUST replace the draft with `/<name> ` (the slash, the command's name, one
  space), exactly as the owner would type it; sending sends the draft text unchanged.
- **FR-010**: Picking or sending a terminal-only command (by name or alias, from either list) MUST be
  refused in the composer with its reason, as today.
- **FR-011**: Lists MUST be kept per session: one session's list never appears in another session's
  menu.
- **FR-012**: A web client MUST keep working against a daemon that sends no command list, showing the
  fixed list.
- **FR-013**: The behaviour MUST be the same on Chromium, Firefox and Safari (constitution VI).

### Key Entities

- **Session command list**: the commands one session offers; its source (the session's own report,
  or the fallback) and its entries. The daemon already holds it per session.
- **Command entry**: name, kind, optional description, optional argument hint, aliases, optional
  terminal-only reason.
- **Fixed list**: the web composer's built-in fallback rows of today.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a session whose Claude Code reports N skills and custom commands, typing `/` in the
  web composer lists all N (100%), each with its description where the session gives one.
- **SC-002**: A session that has reported no list shows exactly today's fixed rows (0 regressions in
  the existing composer tests).
- **SC-003**: After a session reports a new list, its open web menu shows the new entries within 2
  seconds, without a page reload.
- **SC-004**: An end-to-end run picks a session skill from the menu and sends it; the session
  receives the text exactly as shown in the draft.
- **SC-005**: Two sessions with different reported lists never show each other's entries.

## Assumptions

- "The daemon" in the requirements means the server side the web client talks to (the orchestrator
  in front of the session's daemon); where in it the list is computed is a plan decision.
- The daemon's existing per-session list (spec 943) is the single source
  of truth; the web client does not parse Claude Code events itself.
- "Reports none" means the daemon holds the fallback for that session (no reported list and no start
  report naming commands); a start report that names commands without details counts as a session
  list (FR-005 does not apply to it).
- The argument hint is delivered (FR-003) but showing it in the menu is optional; the description is
  what the issue asks for.
- App-handled commands stay out of the web menu, as spec 2061 decided; adding web `/model` or
  `/effort` handling is out of scope.
- The daemon already refuses app-handled and terminal-only commands on send using the same session
  list; that check is unchanged.
- No new settings, no persistence on the client: the list lives as long as the open transcript.

## Out of scope

- Web handling of the app commands `/model`, `/effort` and `/shortcuts`.
- Showing the argument hint in the menu (delivered by FR-003, display optional).
- The desktop's **Open in terminal** offer for terminal-only commands.
- The desktop palette's contains-matching and ranking (spec 943 FR-008).
- Any change to how the session's list is built from Claude Code's reports (spec 943).
