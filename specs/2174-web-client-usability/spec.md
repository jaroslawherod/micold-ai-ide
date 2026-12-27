# Feature Specification: Web client usability improvements

**Feature Branch**: `claude/project-thread-zdmqzt`

**Created**: 2026-12-05

**Status**: Closed 2026-12-06 — shipped in PRs #2177, #2181, #2182, #2183, #2187, #2188, #2189, #2193

**Input**: User description: "Issue #2174 — Web client: usability improvements from the layout
review of 2026-12-05 (main at 2b79c52, mock API, 1440 and 390 px, light and dark). Quick wins
Q1–Q14 and bigger changes B1–B6; all changes in `apps/client` unless noted; strings through the
i18n catalog (en + pl). Additional instruction (jaro, 2026-12-05): move language selection to
Settings." Added scope (jaro, 2026-12-05): "I would also like to rebuild the layout abit to make
more space and make it look like real material design" — User Story 11.

The issue's item IDs (Q1–Q14, B1–B6) are kept beside each requirement so every review item can be
traced to it; requirements from the Material Design 3 layout scope carry the tag (MD3).

## Clarifications

### Session 2026-12-05

- Q: Should the sidebar nest each worktree under the worktree it was created from (a small protocol
  change), or list worktrees flat under their project? → A: Nest under the parent: the client API's
  location carries its parent worktree's location id, filled by the orchestrator from the link the
  daemon already keeps; worktrees with no recorded parent sit under the project's `default` row,
  which is the root. _(decided by user)_
- Q: Which key opens New session, given browsers do not let a page take Ctrl+N? → A: Alt+N (Option+N
  on macOS), matched on the physical N key. _(decided by user)_
- Q: Does Alt+N also fire with other modifiers held, such as AltGr, which Windows reports as
  Ctrl+Alt and which types "ń" on a Polish layout? → A: No: Alt+N fires only with Alt alone (no
  Ctrl, Meta or Shift), as the client's Alt+Up/Down already require. _(agent-resolved:
  apps/client/src/features/navigation/keys.ts#isSessionStepKey)_
- Q: Where does a worktree go when its parent link is missing from the wire (an older orchestrator)
  or names a location the client does not list? → A: Under the project's `default` row, as a
  worktree with no recorded parent; the field is optional on the wire so older peers still parse.
  _(agent-resolved: crates/micold-core/src/protocol/messages.rs#WorktreeSnapshot, optional fields
  carry `#[serde(default)]`)_

**Bugfix**: 2026-12-27 — [BUG-3075] FR-002 narrowed: workers and stopped sessions.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The Overview tells me what needs me and takes me there (Priority: P1)

A user opens the client to see which of their sessions need them. The Overview groups sessions as
a triage board (needs you, then errors, then working, then idle) with counts on top, uses one
meaning of "needs you" everywhere, and every card and session line opens what it shows.

**Why this priority**: The Overview is the landing page. Today its cards do nothing when pressed
and the two "needs you" counts disagree (12 sessions "Waiting for you" against "Need you: 0" in the
mock), so the page that should route the user to work misleads them.

**Independent Test**: With the mock API, open the Overview: the counts agree with the groups, the
needs-you group comes first, pressing a session line opens that session and pressing a card
opens that worktree's changes, by mouse and by keyboard.

**Acceptance Scenarios**:

1. **Given** the Overview shows a worktree card with sessions, **When** the user presses one of its
   session lines, **Then** that session opens. (Q1)
2. **Given** the Overview shows a worktree card, **When** the user presses the card outside any
   session line, **Then** that worktree's Changes view opens. (Q1)
3. **Given** the keyboard focus is on the Overview, **When** the user presses Tab, **Then** each
   card and each session line takes focus in turn, shows a visible focus ring, and Enter or Space
   activates it as a press would. (Q1)
4. **Given** some sessions are in the waiting state and others carry the daemon's attention flag,
   **When** the user reads the status bar's "Need you" count and the Overview's needs-you group,
   **Then** both count the same sessions: every session that is waiting or flagged, ~~without
   exception~~ within the limits of FR-002 (BUG-3075). (Q2)
5. **Given** at least one session needs the user, **When** the user presses "Need you: N", **Then**
   the first session of the needs-you group opens. (Q2)
6. **Given** sessions in several states, **When** the Overview renders, **Then** it shows a count per
   group at the top and the groups in the order needs you, errors, working, idle (stopped sessions
   with idle), each group omitted when empty. (B3)
7. **Given** a session changes state (for example from working to waiting), **When** the snapshot
   update arrives, **Then** the session moves group and the counts change without a reload. (B3)

---

### User Story 2 - Using the client on a phone (Priority: P1)

On a screen narrower than 600 px the client shows one level at a time: the list level is the
Overview, the detail level the chosen session or Changes view in full, with a back arrow to return.
The project tree is one tap away: the top app bar's navigation icon opens it as an MD3 modal
navigation drawer over either level.

**Why this priority**: Today a tapped session opens 4,526 px below the fold at 390 px wide, so the
client is not usable on a phone at all.

**Independent Test**: At 390 px wide, tap a session in the list: its content fills the screen with
no scrolling; tap the back arrow: the list returns at the scroll position it had.

**Acceptance Scenarios**:

1. **Given** a window narrower than 600 px showing the list, **When** the user taps a session,
   **Then** the session replaces the list and its header is at the top of the viewport. (B1)
2. **Given** a session open on a narrow window, **When** the user taps the back arrow or uses the
   browser's Back, **Then** the list returns with its previous scroll position. (B1, Q8)
3. **Given** a session open on a narrow window, **When** the window is widened past 600 px,
   **Then** the wide arrangement shows the sidebar beside the same open session. (B1)
4. **Given** a window narrower than 600 px at either level, **When** the user taps the top app
   bar's navigation icon, **Then** a modal navigation drawer slides in over a scrim holding the
   Overview destination, the filter box, the project tree and Add project; choosing the Overview
   destination, a session or a worktree's Changes badge closes the drawer and shows that view, and
   Escape, a tap on the scrim or the browser's Back closes it without navigating. (B1, MD3)

---

### User Story 3 - Dialogs that behave (Priority: P1)

Every dialog closes with Escape, and the New session dialog starts with the choices the user
most likely wants, so starting a session takes two actions.

**Why this priority**: Escape is the first key users press to back out, and today Paper's dialogs
ignore it on the web. The New session dialog preselects Terminal although the daemon's default is
an agent, so most starts need extra clicks.

**Independent Test**: Open each dialog and press Escape; open New session from a selected worktree
and press Start: an agent session of the daemon's default kind starts in that worktree.

**Acceptance Scenarios**:

1. **Given** any dialog is open (New session, New worktree, Add project, Setup, Rename, End session, Forget project, any confirmation), **When** the user presses
   Escape, **Then** the dialog closes as its Cancel would, unless it is busy with a request, in
   which case it stays open as Cancel would. (Q3)
2. **Given** a worktree is selected or a session in it is open, **When** the user opens New
   session, **Then** that worktree is the preselected location. (Q4)
3. **Given** the daemon reports a default session kind, **When** New session opens, **Then** that
   kind is preselected; Terminal is preselected only when the daemon reports none. (Q4)
4. **Given** many locations, **When** the user types in the location picker's search box, **Then**
   only locations whose project, worktree or branch name contains the text are listed. (Q4)
5. **Given** the New session dialog, **When** it renders, **Then** Start is the one filled
   (primary) button. (Q4)

---

### User Story 4 - Settings as a page, with language and theme (Priority: P2)

Settings becomes its own page with sections: Account, Appearance (Language and Theme), Daemons,
Integrations, Tokens. Language selection lives there and only there; the theme can be System,
Light or Dark.

**Why this priority**: The user asked for the language move explicitly. The settings dialog has
outgrown a dialog, and there is no way to choose a theme other than the system one.

**Independent Test**: Open Settings, go to Appearance, switch the language to Polski and the theme
to Dark: the whole client changes at once, and both choices survive a reload. The header and the
sign-in page show no language picker.

**Acceptance Scenarios**:

1. **Given** the user is signed in, **When** they open Settings, **Then** a page with its own address
   opens, listing the sections Account, Appearance, Daemons, Integrations and Tokens, and the
   browser's Back returns to where they were. (B4)
2. **Given** Settings › Appearance, **When** the user picks a language, **Then** every string in the
   client switches to it at once and the choice survives a reload. (Q7, B4)
3. **Given** the language list, **When** any locale is active (the pseudo locale included),
   **Then** each language name shows in its own language ("English", "Polski"), never
   translated or pseudo-transformed. (Q7)
4. **Given** Settings › Appearance, **When** the user picks System, Light or Dark, **Then** the
   client's colours follow that choice at once, and System follows the operating system's setting
   live; the choice survives a reload. (Q7, B4)
5. **Given** the top bar and the sign-in page, **When** they render, **Then** neither shows a
   language picker. (Q7)
6. **Given** a sign-in page shown before sign-in, **When** the browser's preferred language is
   Polish and no choice was saved, **Then** the page is in Polish. (Q7, assumption A3)
7. **Given** Settings › Account or Settings › Tokens lists tokens or sign-ins with a last-seen time, **When** it renders,
   **Then** the time reads as relative ("3 hours ago") and the full date and time show on hover or
   focus. (Q14)

---

### User Story 5 - A slim top bar and a tidy sign-in page (Priority: P2)

The top bar is a Material Design 3 top app bar about 48 px tall. It holds the navigation icon
(on wide screens it collapses and expands the drawer; below 600 px it opens the drawer as a modal),
then the app name, "Go to… Ctrl+K", a
Settings icon button, and an account icon button whose menu offers Sign out. Sign-in is a centred
card.

**Why this priority**: The header today takes vertical room from every page and carries controls
that belong in Settings.

**Independent Test**: At 1440 px, the top bar measures at most 48 px and holds exactly those five
items at every width; opening the account menu offers
Sign out; the sign-in page shows a centred card at most 400 px wide.

**Acceptance Scenarios**:

1. **Given** a signed-in user, **When** any page renders, **Then** the top bar is at most 48 px tall
   and shows the navigation icon, the app name, a "Go to… Ctrl+K"
   control that opens the quick switcher, a Settings icon button, and an account icon button that
   opens the account menu. (Q7, MD3)
2. **Given** the account menu, **When** the user opens it and chooses Sign out, **Then** they are
   signed out and land on the sign-in page. (Q7)
3. **Given** the sign-in page at any width from 390 px up, **When** it renders, **Then** its content
   sits in one card, centred horizontally, at most 400 px wide (full width less margins below
   that). (Q12)

---

### User Story 6 - A sidebar tree I can navigate (Priority: P2)

The sidebar is a collapsible tree (daemon › project › worktree › session) with a filter box,
sticky actions, icons, its own surface tone, and one Tab stop with arrow-key navigation.

**Why this priority**: The sidebar is the main navigation on wide screens; today it takes about
140 Tab stops to cross, truncates project names to "proje…", and repeats a "Changes" text line under
every worktree.

**Independent Test**: Tab into the sidebar once, use arrow keys to move, expand and collapse;
type in the filter box: only matching rows remain with their ancestors; one more Tab leaves the
sidebar.

**Acceptance Scenarios**:

1. **Given** the sidebar, **When** it renders, **Then** it shows daemons, their projects, each
   project's worktrees, and each worktree's sessions as a tree whose branches can be expanded and
   collapsed. (B2)
2. **Given** keyboard focus enters the sidebar tree, **When** the user presses Tab again, **Then**
   focus leaves the tree; inside it, Up/Down move between visible rows, Right expands or moves to
   the first child, Left collapses or moves to the parent, Home/End go to the first/last row, and
   Enter opens the row. (B2)
3. **Given** the filter box, **When** the user types text, **Then** only rows whose name matches,
   plus their ancestors, are shown; clearing the box restores the previous expansion. (B2)
4. **Given** a long sidebar, **When** the user scrolls it, **Then** the filter box and the sidebar's
   actions (the New session extended FAB and the Add project icon button) stay visible. (B2, MD3)
5. **Given** a project row, **When** it renders, **Then** New worktree is an icon button with a
   tooltip, Setup and Forget are in an overflow menu, and the full project name is readable (it
   wraps or shows in a tooltip, never cut to a fixed short prefix). (Q5)
6. **Given** a worktree with uncommitted changes, **When** its row renders, **Then** a badge or icon
   on that row shows it and pressing it opens the worktree's Changes; no separate "Changes" text
   line appears. (Q6)
7. **Given** the sidebar in light and dark themes, **When** it renders, **Then** it is a standard
   navigation drawer on the theme's surface-container-low tone, distinct from the main pane's
   surface tone, with a divider between them, and its actions carry icons. (Q13, MD3)
8. **Given** worktrees of a project, **When** the tree renders, **Then** each is nested under the
   worktree it was created from (its parent, as the daemon records it), the project's `default`
   row is the root, and a worktree with no recorded parent, or whose parent no longer exists, is
   nested under `default`. (B2)

---

### User Story 7 - A sidebar I can size and hide (Priority: P2)

On wide screens the user drags the sidebar's edge to resize it between 240 and 480 px, or
collapses it to a navigation rail; the browser remembers both.

**Why this priority**: Long project and branch names need room on some screens and none on others.

**Independent Test**: Drag the sidebar edge to 400 px, collapse it, reload: it is still collapsed
to the rail; expand it: it is 400 px wide.

**Acceptance Scenarios**:

1. **Given** a wide window, **When** the user drags the sidebar's edge, **Then** its width follows,
   clamped to 240–480 px. (B5)
2. **Given** the resize handle has keyboard focus, **When** the user presses Left or Right, **Then**
   the width changes in steps within the same bounds. (B5)
3. **Given** the sidebar, **When** the user presses the top app bar's navigation icon, **Then** the
   drawer collapses to a navigation rail at most 80 px wide, the main pane takes the freed space,
   and the rail holds, in order, the icon-only New session FAB, the Overview destination and an
   expand control; pressing the navigation icon or the expand control expands the drawer, which
   is how the filter, the tree and Add project are reached. Settings stays in the top app bar
   only. (B5, MD3)
4. **Given** a width and a collapsed state set in this browser, **When** the page reloads, **Then**
   both are restored. (B5)

---

### User Story 8 - A session pane that reads like a chat and a terminal (Priority: P2)

The session header has a back arrow and a clickable breadcrumb. In an agent session the composer
stays at the bottom, the transcript scrolls above it, and effort is a chip beside Send. A terminal
session sits in a framed surface with a placeholder until output arrives.

**Why this priority**: The composer scrolls away with the transcript today, and a fresh terminal
shows an empty area with no sign that it is connecting.

**Independent Test**: Open a long agent transcript: the composer stays visible while the
transcript scrolls; open a new terminal session: "Connecting…" shows until the first output.

**Acceptance Scenarios**:

1. **Given** an open session, **When** its header renders, **Then** it shows a back arrow in place of
   the "Overview" text button, and a breadcrumb (project › worktree › session) whose project and
   worktree parts open those. (Q8)
2. **Given** an agent session with a transcript taller than the pane, **When** the user scrolls the
   transcript, **Then** the composer stays pinned at the bottom of the pane. (Q9)
3. **Given** the composer, **When** it renders, **Then** the effort level shows as a compact chip
   beside Send that opens the effort choices, and the hint "Enter to send, Alt+Enter for a new line"
   (BUG-2208; the hint was "Ctrl+Enter to send"). (Q9)
4. **Given** a terminal session with no output yet, **When** it renders, **Then** a framed surface
   shows "Connecting…" until the connection opens and "No output yet" once it is open but empty.
   (Q10)
5. **Given** a terminal session, **When** its header renders, **Then** the Paste action sits in the
   header row. (Q10)

---

### User Story 9 - Changes view starts on a file (Priority: P3)

The Changes view selects the first changed file when it opens and, on wide screens, shows the file
list and the diff side by side.

**Why this priority**: Today the view opens on an empty diff and the user must pick a file first.

**Independent Test**: Open Changes for a worktree with changes at 1440 px: the first file's diff is
shown beside the list; at 390 px the list shows first and a tapped file opens as its own level.

**Acceptance Scenarios**:

1. **Given** a worktree with changed files, **When** its Changes view opens, **Then** the first file
   in the list is selected and its diff is shown. (Q11)
2. **Given** a Changes pane 600 px or wider, **When** the Changes view renders, **Then** the file list and the diff sit
   side by side. (Q11)
3. **Given** a worktree with no changes, **When** its Changes view opens, **Then** it says there are
   no changes and selects nothing. (Q11)

---

### User Story 10 - Keyboard use I can discover (Priority: P3)

Pressing "?" shows every shortcut; tooltips name the shortcut of the action they describe; a
shortcut opens New session.

**Why this priority**: Shortcuts exist (Ctrl+K, Alt+Up/Down) but nothing tells the user.

**Independent Test**: Press "?" outside a text field: a sheet lists every shortcut; hover the
New session FAB and look at Go to: they name their shortcuts (Settings has none, D20); press Alt+N: the New session
dialog opens.

**Acceptance Scenarios**:

1. **Given** focus is not in a text field, **When** the user presses "?", **Then** a sheet lists every
   shortcut with its action, and Escape closes it. (B6)
2. **Given** a control that has a shortcut, **When** the user hovers or focuses it, **Then** its
   tooltip names the shortcut. (B6)
3. **Given** focus is not in a text field and no dialog is open, **When** the user presses the New
   session shortcut, Alt+N (Option+N on macOS), **Then** the New session dialog opens. (B6)

---

### User Story 11 - A Material Design 3 layout with more room for content (Priority: P2)

The client looks and behaves like a Material Design 3 app built from the component library it
already uses: a top app bar, a navigation drawer that collapses to a rail, a floating action
button for New session, icon buttons and overflow menus instead of rows of text and outlined
buttons, and surface tones and elevation that separate the regions. The content pane gets the
space the chrome gives back.

**Why this priority**: The user asked for it (2026-12-05). It shares the top bar, sidebar and
dialog work of User Stories 3, 5, 6 and 7, so it ships with them rather than after them; the
stories it does not touch keep their own priority.

**Independent Test**: At 1440 × 900 px in light and dark, open a session: the top app bar, the
drawer and the content pane each sit on their own surface tone; New session is a FAB; every pane
header and card shows its actions as icon buttons with tooltips plus at most one text button;
collapsing the drawer to the rail widens the content pane by the difference.

**Acceptance Scenarios**:

1. **Given** a wide window, **When** any signed-in page renders, **Then** New session is an
   extended FAB ("New session" with an icon) at the top of the drawer, or an icon-only FAB at the
   top of the rail when the drawer is collapsed, and pressing it opens the New session dialog.
   (MD3)
2. **Given** a window narrower than 600 px showing the list level, **When** it renders, **Then**
   New session is a FAB at the bottom end corner of the screen that does not cover the last list
   row when the list is scrolled to its end; the detail level shows no FAB. (MD3, B1)
3. **Given** a pane header (session, Changes, Overview, Settings section) or an Overview card,
   **When** it renders, **Then** its actions are icon buttons, each with a tooltip and an
   accessible name, at most one of them is a text button, and actions beyond four, or rarely used
   or destructive ones (End session, Forget project, Rename), sit in an overflow menu. (MD3, Q5)
4. **Given** light and dark themes, **When** the main layout renders, **Then** the drawer or rail,
   the content pane, the cards in it and any open menu or dialog are each on a different MD3
   surface tone or elevation level, and the top app bar takes the scrolled-under tone when the
   content beneath it scrolls. (MD3, Q13)
5. **Given** any view, **When** it renders, **Then** it shows at most one filled button, which is
   its main action. (MD3, Q4)
6. **Given** a 1440 × 900 window with the drawer at its default width, **When** a session is open,
   **Then** the content pane is at least 1100 px wide and the chrome above the session's content
   (top app bar and session header) is at most 112 px tall; with the drawer collapsed to the rail
   the content pane is at least 1340 px wide. (MD3)
7. **Given** the keyboard, **When** the user tabs through the layout, **Then** the order is top app
   bar, drawer or rail (FAB first), then content pane, and every icon button and FAB shows a
   visible focus indicator; below 600 px, opening the modal drawer moves focus to its Overview
   destination and keeps it inside the drawer, and closing it returns focus to the navigation
   icon. (MD3)

### Edge Cases

- **Empty**: no daemon online, no projects, or no sessions: the Overview shows an empty state with
  the next action (Add project or New session), not empty groups; the triage counts read 0. A
  filter that matches nothing shows "No matches" and keeps the filter box. New session with no
  selected worktree preselects the first online location, as today. A daemon that reports no
  default kind leaves Terminal preselected.
- **Failure**: a daemon going offline greys its subtree in the sidebar and removes its sessions from
  the Overview counts with an offline note. A terminal that never connects keeps "Connecting…" and
  then shows the connection error the client already reports. When the browser refuses local
  storage (private mode, quota), sidebar width, collapsed state, theme and language fall back to
  defaults for the page's life without an error.
- **Concurrency (Principle II)**: sessions change state while the user looks at the Overview or the
  tree; counts, groups and badges update live and keyboard focus stays on the same session row
  when it moves group. "Need you: N" opens the first needs-you session at the moment of the press;
  if it no longer needs the user, the next one opens, or nothing when none remain. A session ended
  in another window while open on a phone returns the phone to the list with a notice. Two tabs of
  one browser share the remembered sidebar width, collapsed state, theme and language: the last
  change wins and the other tab applies it at its next load.
- **Sessions needing attention while open**: the session open in view is left out of "Need you"
  (as today for the attention flag) and counted again when the user leaves it.
- **Browser differences (Principle VI)**: Escape, "?" (Shift+/ on US layouts, a different key on
  others: match the typed character, not the key code), Ctrl+K, Enter in the composer and the resize drag
  behave the same on Chromium, Firefox and Safari; on macOS, Cmd stands in for Ctrl and the hints
  say so. Safari's Escape-exits-fullscreen does not also close a dialog twice.
- **Missing parent link**: an older orchestrator that sends no parent, or a parent id naming a
  location not listed in that project, puts the worktree under `default`; when a parent worktree is
  removed, its children move under `default` live, keeping focus on the focused row. AltGr+N
  (Ctrl+Alt+N on Windows, "ń" on a Polish layout) does not open New session.
- **Long names**: project, worktree and session names longer than the sidebar wrap or truncate with
  the full name in a tooltip at every sidebar width from 240 to 480 px.
- **Right-to-left**: the back arrow, breadcrumb separators, the sidebar side and the resize
  direction mirror under a right-to-left locale (layout uses start/end only), and so do the rail
  and the phone FAB's corner.
- **FAB with nowhere to start**: when no daemon is online the New session FAB stays visible but
  disabled, with a tooltip saying why; while a dialog is open the FAB is not reachable behind it.
- **Overflow menus**: a menu opened near a screen edge stays fully on screen; Escape or a press
  outside closes it and returns focus to its icon button.
- **Icon buttons without text**: every icon-only control has a tooltip on hover and focus and an
  accessible name; on touch, a long press shows the tooltip.

## Requirements *(mandatory)*

### Functional Requirements

**Overview (Q1, Q2, B3)**

- **FR-001**: Each Overview card MUST be a focusable control that opens its worktree's Changes view
  when pressed or activated by Enter/Space, and each session line within it MUST be a focusable
  control that opens that session. (Q1)
- **FR-002**: A session "needs you" when its state is waiting or the daemon flagged it for
  attention, and it is not the session open in view, with two exceptions (BUG-3075). A coordinator's
  worker (the session a child row names) needs you only while it waits for your own answer (the row is
  waiting on the user: a permission prompt or a question for you) or its pod waits for your decision
  (kept); a finished turn does not count, and a worker whose pod is unreachable is not counted (the
  offline note and the coordinator desk show it). A stopped session does not need you, whoever
  started it, unless it is a worker whose pod waits for your decision. The status bar count, the
  Overview's needs-you group, the attention list, the badge on All sessions, the browser notifications
  and the needs-you marks on sidebar and run rows MUST all use this one definition. A browser
  notification for a worker whose question already waits for the user is left to the question's own
  notification. A worker that finished its turn and does not need you reads as idle, not as waiting
  for you, in the sidebar, the Overview and runs. (Q2)
- **FR-003**: Pressing the "Need you: N" status MUST open the first session of the needs-you group;
  the control MUST be absent or inert when N is 0. (Q2)
- **FR-004**: The Overview MUST group sessions as needs you, errors, working, idle (stopped with
  idle), in that order, omit empty groups, and show each group's count at the top of the page.
  (B3)

**Layout and navigation (B1, Q8, Q7, Q12)**

- **FR-005**: Below 600 px the client MUST show one level at a time: the list level is the
  Overview and the detail level a session or Changes view, with a back arrow and browser Back
  returning to the list at its previous scroll position. Below 600 px the top app bar's navigation
  icon MUST open an MD3 modal navigation drawer over a scrim holding, in order, the Overview
  destination, the filter box, the tree and Add project (New session stays the list level's FAB of
  FR-038, covered and inert under the scrim while the drawer is open); choosing the Overview destination, a session or a Changes badge MUST close it and show
  that view, and Escape, a tap on the scrim or browser Back MUST close it without navigating. From
  600 px up the client MUST show the sidebar beside the detail, and an open modal drawer MUST give
  way to it. (B1, MD3)
- **FR-006**: The session header MUST show a back arrow in place of the "Overview" text button and a
  breadcrumb whose project and worktree parts are links. (Q8)
- **FR-007**: The top bar MUST be an MD3 top app bar at most 48 px tall containing exactly the
  navigation icon (FR-005, FR-026), the Micold mark and the app name as one home link, a "Go to… Ctrl+K" control, a
  Settings icon button and an account icon button whose menu offers Sign out. (Q7, MD3)
  The mark precedes the name, and the two are one link named "Micold home" (localized) that opens
  the Overview (`/`, no `?session`, no `?changes`) from every screen, Settings, an open session and
  the Changes view included; on the bare Overview (no session, changes or file) it leaves the screen
  as it is. (BUG-2231)
- **FR-008**: The sign-in page MUST show its content in one card centred horizontally, at most
  400 px wide, with no language picker. (Q7, Q12)

**Dialogs (Q3, Q4)**

- **FR-009**: Every dialog in the client MUST close on Escape exactly as its Cancel/close action
  would, including staying open while busy; Escape MUST close only the topmost dialog. Settings is a
  page (FR-013), not a dialog: Escape does nothing there, and browser Back leaves it. (Q3)
- **FR-010**: The New session dialog MUST preselect the selected or open worktree when there is one,
  and the daemon's default session kind when the daemon reports one. (Q4)
- **FR-011**: The New session location picker MUST offer a search box that filters locations by
  project, worktree and branch name, case-insensitively. (Q4)
- **FR-012**: Start MUST be the New session dialog's only filled button. (Q4)

**Settings (B4, Q7, Q14)**

- **FR-013**: Settings MUST be a page with its own address and the sections Account, Appearance,
  Daemons, Integrations and Tokens, reachable from the top bar; browser Back MUST leave it. All
  settings the current dialog offers MUST be reachable in one of these sections. (B4)
- **FR-014**: Language selection MUST be offered in Settings › Appearance and nowhere else; the
  header and the sign-in page MUST NOT show it. (Q7, user instruction 2026-12-05)
- **FR-015**: Each language MUST be named in its own language, unchanged by the active locale and by
  the pseudo locale. (Q7)
- **FR-016**: Settings › Appearance MUST offer the theme System, Light or Dark; the choice MUST apply
  at once, System MUST follow the operating system live, and the choice MUST persist in the
  browser. Default: System. (Q7, B4)
- **FR-017**: Every "Last seen" time in Settings MUST read as relative time, with the full date and
  time available on hover and focus. (Q14)

**Sidebar (B2, B5, Q5, Q6, Q13)**

- **FR-018**: The sidebar MUST be a tree daemon › project › worktree › session, with worktrees
  nested under their parent worktree (FR-022), whose daemon, project and worktree rows expand and
  collapse. Opening a session opens the rows above its row once, so the open session's row shows
  wherever its worktree nests; a row the user closes afterwards stays closed. (B2; D19)
- **FR-019**: The tree MUST be a single Tab stop and support Up, Down, Left, Right, Home, End and
  Enter as in User Story 6, scenario 2. (B2)
- **FR-020**: A filter box MUST narrow the tree to matching rows and their ancestors, and clearing it
  MUST restore the prior expansion. (B2)
- **FR-021**: The standard drawer MUST hold, in order, the extended New session FAB (FR-038), the
  Overview destination, the filter box, the tree, and an Add project action at the tree's end; the
  FAB, the Overview destination and the filter box MUST stay visible while the tree scrolls.
  Settings MUST NOT be in the drawer or the rail; it is reached from the top app bar only. (B2,
  MD3)
- **FR-022**: Worktrees MUST nest under the worktree they were created from; the project's
  `default` row is the root, and a worktree with no recorded parent, or whose parent no longer
  exists, MUST nest under `default`. To make this possible, the client API's location MUST carry
  its parent worktree's location id as an optional field (absent when there is none), filled by
  the orchestrator from the worktree-parent link the daemon already keeps (specs 1857, 1945). A
  parent id that is absent, or names a location the client does not list in that project, MUST be
  treated as no recorded parent. (B2)
- **FR-023**: A project row MUST offer New worktree as an icon button and Setup and Forget in an
  overflow menu, and MUST show the full project name by wrapping or a tooltip. (Q5)
- **FR-024**: A worktree with changes MUST show that on its own row as a badge or icon that opens
  its Changes view; the separate "Changes" line MUST go. (Q6)
- **FR-025**: The sidebar MUST be an MD3 standard navigation drawer on the surface-container-low
  tone, distinct from the main pane's surface tone, with a divider between them, in light and
  dark, and its actions MUST carry icons with accessible labels. (Q13, MD3)
- **FR-026**: On wide screens the drawer MUST be resizable by pointer and keyboard between 240 and
  480 px (default 300 px) and collapsible, from the top app bar's navigation icon, to an MD3
  navigation rail at most 80 px wide holding, in order, the icon-only New session FAB, the
  Overview destination and an expand control; the filter, the tree and Add project MUST be
  reached by expanding the rail back to the drawer. Width and collapsed state MUST persist per
  browser. (B5, MD3)

**Session pane and Changes (Q9, Q10, Q11)**

- **FR-027**: In an agent session the composer MUST stay pinned to the bottom of the session pane
  while the transcript scrolls above it. (Q9)
- **FR-028**: The effort picker MUST be a compact chip beside Send, and the composer MUST show an
  "Enter to send, Alt+Enter for a new line" hint (Option on macOS). (Q9; amended by BUG-2208)
  Enter sends; Alt+Enter and Shift+Enter insert a new line at the caret; Ctrl/Cmd+Enter still sends;
  nothing is sent while an IME composes or when the draft is blank; an open slash-command list still
  takes Enter (not Alt/Shift+Enter, which add a new line) for the highlighted row. On a touch-only device (`(hover: none) and (pointer: coarse)`)
  and on native, Enter keeps inserting a new line and Send sends, and the hint is not shown: the web
  cannot tell that a hardware keyboard is attached. The `?` sheet lists Enter (send) and Alt/Option+Enter,
  Shift+Enter (new line). The large editor keeps Ctrl/Cmd+Enter as Done.
- **FR-029**: A terminal session MUST render in a framed surface, show "Connecting…" before the
  connection opens and "No output yet" while connected without output, and place Paste in its
  header row. (Q10)
- **FR-030**: The Changes view MUST select the first changed file on open and, when the Changes pane
  is 600 px or wider, show the list and the diff side by side; when the pane is narrower it MUST show
  the file list first, with the first
  file marked, and open a tapped file's diff as its own level with a back arrow to the list. (Q11)

**Keyboard (B6)**

- **FR-031**: "?" outside a text field MUST open a sheet listing every shortcut; it closes on
  Escape. (B6)
- **FR-032**: Tooltips of controls that have a shortcut MUST name it. (B6)
- **FR-033**: Alt+N (Option+N on macOS), with no Ctrl, Meta or Shift held, MUST open the New
  session dialog outside text fields when no dialog is open, matched on the physical N key (`KeyboardEvent.code` `KeyN`, since Option+N is a
  dead key on macOS); the "?" sheet and the New session FAB's tooltip MUST name it. Ctrl+N is not
  used: browsers reserve it and do not deliver it to the page. (B6)

**Material Design 3 layout (MD3; reconciles Q4, Q5, Q7, Q13, B1, B5)**

The top app bar is FR-007, the drawer's tone FR-025, and the drawer's size, collapse and rail
FR-026; the requirements below add only what those do not cover.

- **FR-038**: New session MUST be an MD3 FAB: extended ("New session" with an icon) at the top of
  the drawer, icon-only at the top of the rail, and at the bottom end corner of the list level
  below 600 px, never covering the last list row. Exactly one New session FAB MUST be visible and
  operable at a time, except none on the phone's detail level and none while the phone's modal
  drawer is open, whose scrim covers the list level's FAB and makes it inert. It MUST be disabled
  with an explanatory tooltip when no daemon is online. (MD3)
- **FR-039**: Pane headers (session, Changes, Overview, Settings sections) and Overview cards MUST
  present their actions as icon buttons with tooltips and accessible names, with at most one text
  button each; actions beyond four, and rarely used or destructive ones, MUST sit in an overflow
  menu. This generalises FR-023's project-row rule. (MD3, Q5)
- **FR-040**: Each view MUST show at most one filled button, its main action; other buttons MUST
  use a lower-emphasis MD3 style (tonal, outlined or text). This generalises FR-012. (MD3, Q4)
- **FR-041**: The layout's regions MUST be separated by MD3 surface tones and elevation from the
  theme, in light and dark: the drawer or rail, the content pane, cards in the content pane, and
  menus and dialogs each on a distinct tone or elevation level; the top app bar MUST take the
  scrolled-under tone while content scrolls beneath it. No component MAY use a colour that does not
  come from the theme. (MD3, Q13)
- **FR-042**: With the drawer at its default width in a 1440 × 900 window, the content pane MUST be
  at least 1100 px wide and the chrome above an open session's content at most 112 px tall; with
  the drawer collapsed to the rail the content pane MUST be at least 1340 px wide. (MD3)
- **FR-043**: With the standard drawer or the rail, keyboard focus order MUST run top app bar,
  drawer or rail (FAB first), content pane. Below 600 px, opening the modal drawer (FR-005) MUST
  move focus to its Overview destination and trap it in the drawer until it closes, and closing it
  MUST return focus to the navigation icon. Every icon button, FAB, menu item and rail destination
  MUST show a visible focus indicator. (MD3)

**Cross-cutting**

- **FR-034**: Every new or changed user-visible string MUST come from the i18n catalog with English
  and Polish entries. (issue)
- **FR-035**: Every new control MUST be reachable and operable by keyboard, carry an accessible
  name, and show a visible focus indicator, in light and dark themes.
- **FR-036**: New interactive elements (icon button with tooltip, overflow menu, tree, resizable
  panel, chip, shortcut sheet, top app bar, navigation drawer and rail, FAB) MUST come from the
  client's shared component library, created there when missing (Principle VIII).
- **FR-037**: The user guide (`docs/user-guide/web-client.md`) MUST describe the new Overview,
  phone layout, sidebar (drawer and rail), New session FAB, Settings page (with Language and
  Theme), and shortcuts in the same change that ships each (Principle VII).

### Key Entities

- **Needs-you set**: the sessions that are waiting or flagged for attention (workers and stopped
  sessions as FR-002 limits them, BUG-3075), minus the one in view;
  drives the status count, the Overview's first group and the "Need you" jump.
- **Triage group**: needs you, errors, working, idle; each session belongs to exactly one, in that
  priority order.
- **Browser preferences**: language, theme (System/Light/Dark), sidebar width (240–480 px) and
  sidebar collapsed state, kept per browser, not per account.
- **Sidebar tree row**: a daemon, project, worktree or session, with an expanded state for the
  first three and a parent for every row but daemons.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the mock data set, the "Need you" count equals the size of the Overview's needs-you
  group in 100% of states (today 0 against 12).
- **SC-002**: At 390 px wide, a tapped session's header is visible with zero scrolling (today it
  lands 4,526 px below the fold).
- **SC-003**: Crossing the sidebar with Tab takes 1 stop (today about 140).
- **SC-004**: Each dialog listed in User Story 3 closes on Escape on Chromium, Firefox and Safari:
  100% of dialogs on all three.
- **SC-005**: From a selected worktree, starting a session of the daemon's default kind takes 2
  actions (open New session, press Start).
- **SC-006**: Every Overview card and session line opens its target in 1 press or 1 key.
- **SC-007**: The top bar measures at most 48 px tall at 1440 px wide, and no page outside Settings
  shows a language picker.
- **SC-008**: Theme, language, sidebar width and collapsed state survive a reload in 100% of
  trials in each of the three browsers.
- **SC-009**: With the language set to English and then to Polish, 0 strings in the client show
  in the other language or as a raw message key.
- **SC-010**: The "?" sheet lists 100% of the client's keyboard shortcuts.
- **SC-011**: At 1440 × 900 with an open session, the content pane is at least 1100 px wide (at
  least 1340 px with the drawer collapsed) and the chrome above the session's content is at most
  112 px tall.
- **SC-012**: Across every view at 1440 and 390 px, 0 views show more than one filled button and 0
  pane headers or cards show more than one text button.
- **SC-013**: In light and dark, the drawer or rail, the content pane, cards in it, and menus and
  dialogs are each on a distinct MD3 surface tone or elevation level, and all text and icons on
  them meet WCAG 2.1 AA contrast (4.5:1 for text, 3:1 for icons).
- **SC-014**: 100% of the colours the client's components show come from the active theme, so
  switching between light and dark restyles every component and none keeps a fixed colour.

## Assumptions

- **A1 (Q2)**: "Count both" is chosen over renaming the state: a session needs you when it is
  waiting or attention-flagged (limited by FR-002, BUG-3075). The state label "Waiting for you" stays, except
  on a coordinator's worker that does not need you, which reads "Idle" (FR-002, BUG-3075).
- **A2**: All changes are in `apps/client` plus `docs/`, except the one protocol change FR-022 needs:
  the client API's location gains the parent worktree's location id, which the orchestrator fills
  from the daemon's existing worktree-parent link. The daemon's default session kind is already
  available to the client (Settings shows it).
- **A3**: Before sign-in, the client uses the language saved in this browser, else the browser's
  preferred language when the catalog has it, else English.
- **A4**: Language, theme and sidebar preferences are per browser (local), not synced to the
  account.
- **A5**: The phone layout's breakpoint is the client's existing 600 px; tablets at 600 px and up get
  the wide arrangement with a collapsible sidebar.
- **A6**: "Errors" are sessions in the error state; stopped sessions join idle.
- **A7**: The work is too large for one pull request; the plan splits it into milestones by user
  story, each shippable alone in priority order (constitution, Task-size gate).
- **A8 (MD3)**: "Real Material Design" means Material Design 3 as the client's component library
  (React Native Paper 5, already in use) and its theme (`apps/client/src/theme`, which already
  carries the MD3 surface-container roles) implement it; sizes follow the MD3 guidelines (rail at
  most 80 px, FAB 56 px, 48 px touch targets) except the top app bar, kept at 48 px instead of
  MD3's 64 px because Q7 asks for a slim bar and the user asked for more space.
- **A9 (MD3)**: The MD3 scope is the app shell and the controls named in User Story 11; it does not
  restyle the content the panes render (transcript, terminal output, diffs) beyond FR-027–FR-030.

## Out of Scope

- Changes to the daemon, orchestrator or protocol beyond carrying a worktree's parent link to the
  client (FR-022); recording parents for worktrees the daemon has no link for.
- New themes or colour tokens beyond light and dark; a high-contrast theme.
- Native mobile apps; the phone layout is the web client in a phone browser.
- Syncing preferences across browsers or devices.
- Rebinding keyboard shortcuts.
- Material You dynamic colour (a palette from a wallpaper or a user-chosen seed), a bottom
  navigation bar on phones, and custom motion beyond the component library's defaults.
- Replacing the component library or its icon set.
