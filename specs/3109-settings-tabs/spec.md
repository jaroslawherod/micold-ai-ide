# Feature Specification: Settings with Real Tabs, Loaded When Opened

**Feature Branch**: `claude/project-thread-g5953f`

**Created**: 2026-12-28

**Status**: Closed 2026-12-28 — shipped in PR #3112. Never run: the kind stack's browser check (`scripts/e2e/e2e-desk-browser.mjs`)

**Input**: User description: "redesign the settings to use real tabs with lazy load" (issue #3109)

## Background: what exists today

- Settings is a full-window page with up to seven sections: Account, Appearance, Projects, Coordinators,
  Integrations, Tokens and, for an owner, Users. All of them are on one long scrolling page.
- The row under the title looks like tabs, but its entries are links that scroll to a section's card.
- Opening Settings builds every section and requests the data of all of them, whichever one the person wants.
- While a section waits for its data, parts of it are blank.

This feature replaces how the sections are laid out and reached: 2277 FR-010 (the index) and the grid of sections
that followed it. It keeps the rest of 2174 and 2277: the page's own address, the full window, the way back, and
the titled, bounded groups inside a section.

## Terms

- **Tab**: an entry in the row under the title. Each names one section.
- **Panel**: the area under the row that holds the section of the selected tab.
- **Opened**: a tab is opened when it becomes the selected one, by a press, the keyboard or the address. It stays
  "opened before" until the person leaves Settings or reloads the page.

## Clarifications

### Session 2026-12-28

- Q: What shows when a person stops being an owner while on the Users tab? → A: An owner who becomes an operator loses the Users tab, and the panel says they are not allowed, as for an address that names Users; one who becomes a viewer gets the viewer's page. _(agent-resolved: apps/client/src/features/platform/settings/SettingsPage.tsx#SettingsPage)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See one section at a time (Priority: P1)

A person opens Settings, picks a tab and sees that section alone.

**Why this priority**: It is what the user asked for; everything else builds on it.

**Independent Test**: Open Settings, pick each tab in turn, and check that its section is the only one on the page
and that the address, a reload and Back follow.

**Acceptance Scenarios**:

1. **Given** Settings opened without a section in its address, **When** it shows, **Then** Account is selected and
   is the only section on the page.
2. **Given** any tab is selected, **When** the person picks another, **Then** the panel shows that section (from its
   top when it is opened for the first time, where the person left it when it was opened before), no other section
   can be seen, reached by keyboard or read by a screen reader, and the address names the new section.
3. **Given** an address that names a section, **When** it is opened or reloaded, **Then** that section's tab is
   selected and its section shows.
4. **Given** the person came from another page and picked several tabs, **When** they press the browser's Back
   once, **Then** they are on the page they came from.
5. **Given** text typed and not saved in one tab, **When** the person picks another tab and comes back,
   **Then** the text is still there.

---

### User Story 2 - Load a section when it is first opened (Priority: P1)

A person who opens Settings for one thing waits for that thing only.

**Why this priority**: The second half of the request. Without it the tabs would only hide work still being done.

**Independent Test**: Record the requests while opening Settings on Appearance and then opening Tokens; hold back
the answers and look at the panel.

**Acceptance Scenarios**:

1. **Given** Settings opens at Account or Appearance, **When** it has settled, **Then** no request for any other
   section's data was sent.
2. **Given** a tab that was not opened before, **When** it is opened, **Then** its data is requested then.
3. **Given** a tab whose data has not arrived, **When** it is shown, **Then** a loading indicator stands where the
   data will be, and it is replaced by the data or by the reason it could not be read.
4. **Given** a tab whose data has loaded, **When** the person leaves it and comes back, **Then** its content shows
   at once with no loading indicator.
5. **Given** a tab is still loading, **When** the person picks another, **Then** the other shows without waiting
   for the first, and the first one's late answer does not change what is on screen.

---

### User Story 3 - Use the tabs by keyboard, screen reader and phone (Priority: P2)

A person who does not use a mouse, or who is on a phone, reaches every section.

**Why this priority**: Real tabs carry a promise about keyboard and announcement that links do not.

**Independent Test**: Reach every section with the keyboard alone, run an accessibility check in both themes, and
repeat at 360 px wide.

**Acceptance Scenarios**:

1. **Given** the row of tabs, **When** a person tabs into it, **Then** focus lands on the selected tab, and the next
   Tab press leaves the row for the panel.
2. **Given** focus on a tab, **When** the person presses Left or Right, Home or End, **Then** focus moves to the
   neighbour (wrapping at the ends), the first or the last tab, and nothing is opened or requested until they press Enter or
   Space.
3. **Given** a screen reader, **When** it reaches the row, **Then** it announces a named list of tabs, each tab's
   name and position and which is selected, and the panel by the name of its tab.
4. **Given** a window 360 px wide, **When** the person opens Settings at the last tab, **Then** the selected tab is
   in view in the row, every other tab can be reached by scrolling the row sideways, and the page itself does not
   scroll sideways.

### Edge Cases

- **The address names no known section** (a typo, or the removed Daemons section): Account opens, as today.
- **The address names Users and the person is an operator** (may change settings, but is not an owner): the panel
  says that they are not allowed, as today. No Users tab shows, no tab is selected, and Tab lands on the first tab.
- **A viewer**: sees the read-only notice and the read-only Projects, with no tabs, whatever section the address
  names, Users included, as today. While Projects waits for its data it shows a loading indicator, and then the data
  or the reason it could not be read (FR-008).
- **The person's role is not known yet**: neither tabs nor a section show until it is, as today. The page shows a
  loading indicator, announced to screen readers, in their place; then the section in the address opens. When the
  connection that brings the role fails, the app's connection message above the page says so, as today; once the app
  has stopped trying, that message, "Cannot reach the orchestrator" with its Retry, is what shows and the indicator
  goes, until Retry starts a new attempt.
- **The role changes while Settings is open**: tabs and content follow the new role without a reload. A person who
  becomes an owner gets the Users tab; the tab they are on stays selected. An owner who becomes an operator while
  on Users loses the tab, and the panel says that they are not allowed, as for an address that names Users. Anyone
  who becomes a viewer, on Users or on any other tab, gets the viewer's page in place of the tabs.
- **A section's data cannot be read**: its panel says why in place of the loading indicator, and asks again when
  the tab is opened again, or on its retry where opening a tab does not ask (FR-007). Other tabs are not affected.
- **Data two sections share** (the list of GitHub tokens, in Tokens and in Projects): it is requested by whichever
  opens first, once, and a change made in one shows in the other. When it cannot be read, Tokens says why, and
  Projects still shows the projects and says itself why the tokens are missing. Opening either tab again asks
  again. This rule covers the token list only: the orchestrator's list of projects, which Projects and Tokens (its
  upstreams) both use, is read by each of them as today.
- **A save is under way when the person picks another tab**: it finishes, and its result, or the reason it was
  refused, is there when they come back.
- **A daemon connects or goes away while Settings is open**: the opened tabs that have a part per daemon follow,
  as today; a tab not opened before requests nothing.
- **An empty section** (no projects, no daemon online): shows the text it shows today, never an endless loading
  indicator.
- **Settings open in two windows, or by two people**: each has its own selected tab and unsaved text; saved changes
  are seen as today.
- **Leaving Settings or reloading the page with unsaved text**: the text is lost, as today.
- **Browsers**: the same in Chromium, Firefox and Safari.

## Requirements *(mandatory)*

### Functional Requirements

**Tabs**

- **FR-001**: Settings MUST show the section of the selected tab and no other. A section that is not selected MUST
  NOT be visible, focusable or announced. The one case with no selected tab is an address that names Users for an
  operator (a person who may change settings but is not an owner): the panel then holds the Users section, which says
  they are not allowed. A viewer has neither tabs nor panels: they get the viewer's page, whatever the address names.
- **FR-002**: The tabs MUST be the sections of today in today's order. Users MUST have a tab for an owner only, and
  whether to show it MUST NOT cost a request for the list of users.
- **FR-003**: Picking a tab MUST select it and make the address name its section, without adding a step to the
  browser's history. An address that names a section MUST open its tab, except Users for an operator, and any
  section for a viewer (FR-001).
- **FR-004**: The row of tabs and the way back MUST stay in place while a panel scrolls. A tab opened for the first
  time MUST show from its top; a tab opened again MUST show where the person left it.
- **FR-005**: Text typed and choices made but not saved in a tab MUST survive switching between tabs, until the
  person leaves Settings or reloads the page.

**Loading**

- **FR-006**: A section's content MUST NOT be built and its data MUST NOT be requested before its tab is first
  opened. Data the app reads on every page (who is signed in, the sidebar's projects, daemons, questions that wait)
  is not a section's data. The orchestrator's list of projects, which Projects and Tokens use, is a section's data.
- **FR-007**: Opening again a tab whose data has loaded MUST show its content at once and MUST NOT bring back the
  loading indicator. A tab opened again while still loading MUST show its indicator until the answer, without a
  second request. A tab whose read failed MUST show the reason and ask again when it is opened again; no retry
  control is needed there beyond those the sections have today. Where opening a tab does not ask again (a viewer's
  page, which has no tabs, and what comes with the app's first snapshot), the reason MUST offer a retry.
- **FR-008**: Every part of a section that waits for its data MUST show a loading indicator, announced to screen
  readers, in its place. When the read fails, the reason MUST take the indicator's place. This covers a viewer's
  Projects too. While the person's role is not known, the page MUST show such an indicator in place of the tabs
  and the panel, until the app stops trying to connect and its connection message gives the reason and a Retry.
- **FR-009**: A section that refreshes its data by itself at intervals MUST do so only while it is shown, and MUST
  refresh when it is shown again. A refresh MUST NOT discard unsaved text.

**Access and languages**

- **FR-010**: The row MUST be exposed as a named list of tabs with one selected, and the panel as belonging to its
  tab. The keyboard MUST work as in story 3, scenarios 1 and 2. In the case FR-001 names, where no tab is
  selected, the panel MUST be named "Users".
- **FR-011**: The page MUST work from 360 px to 1920 px wide without scrolling sideways, and the selected tab MUST be
  in view in the row.
- **FR-012**: Every text, including the loading indicator's accessible name, MUST be in every language of the app,
  and the page MUST have no contrast fault (WCAG AA) in the light and the dark theme.
- **FR-013**: What each section offers MUST NOT change, and each group inside a section MUST keep its title and
  visible boundary.

**Proof and documentation**

- **FR-014**: An end-to-end test MUST cover switching tabs (one section on the page, unsaved text kept, the address, Back)
  and the lazy load (no request for a tab before it is opened, the loading indicator while it waits).
- **FR-015**: The user documentation of the Settings page MUST describe the tabs in place of the scrolling page.

### Out of scope

- New settings, and changes to what a section can do or who may use it.
- Settings dialogs outside the Settings page.
- Tabs inside a section, or regrouping settings between sections.
- Warning about unsaved text when leaving Settings, and keeping it across a reload.
- Loading the program code of each section separately: "loaded" here means a section's content and data.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With any tab selected, exactly one section is on the page.
- **SC-002**: Opening Settings at Account or Appearance sends no request for section data, where today it sends those of every section.
- **SC-003**: With a tab's answers held back, the panel is never blank: a loading indicator is there in every tab
  that reads data. The same holds for a viewer's Projects, and for the page while the role is not known.
- **SC-004**: Every section is reached with the keyboard alone, and an automated accessibility check finds no
  contrast or role fault on any tab, in light and dark, at 360 px and 1280 px.
- **SC-005**: After any number of tab changes, one Back leaves Settings, and unsaved text is still in every tab until then.

## Assumptions

- Arrow keys move focus only, and Enter or Space opens the tab: opening on focus would request the data of every tab passed on
  the way, against the point of this feature.
- The row scrolls sideways on a narrow window, as today, rather than turning into a menu.
- "Lazy load" covers a section's content and its data, which is what the issue's acceptance asks. Splitting the
  program's code is not needed for it.
- Unsaved text is kept in the open page only. Secrets typed into a field are not stored anywhere new.
- After a failed read, what a person can do is open the tab again, plus what the section offers today.
- The role the app already knows decides whether the Users tab shows; the orchestrator still decides who may read
  the users.
