# Feature Specification: Refine Settings

**Feature Branch**: `claude/project-thread-dshhmq`

**Created**: 2026-12-08

**Status**: Closed 2026-12-09 — shipped in PRs #2278, #2281, #2301, #2302, #2305

**Input**: User description: "refine settings. Add more per project settings like default prompt, mcp servers tokens . Right now it looks like it's a bit out of sync there are projects that I've removed but there is no project that I've added recently. Make it more usefull - improve user experience on how to see when sections starts when ends use material cards, make settings full screen"

## Background

The Settings page lists "projects" in its Tokens section from the orchestrator's **project registry**, a store that is separate from the **project list the sidebar shows** (the projects the connected daemons report). Nothing keeps the two in step: adding, cloning or forgetting a project in the sidebar never touches the registry. Registry rows appear only from the one-time daemon migration, from a manual "add by identity" and from a token mapping, and nothing removes one. The page also reads the registry once and refreshes only when the token list changes. This is why Settings lists projects the user removed and omits one added recently.

Today a project's settings are scattered over one long, unbroken column inside a section of a page that shares the screen with the app's navigation drawer: token mapping, repository and branch, Git author, Jira, environment allowlist and daemon placements run together with no visible start or end.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Settings lists the projects I actually have (Priority: P1)

I add a project in the sidebar (by path or by GitHub URL, or by cloning) and open Settings: it is listed. I forget a project in the sidebar and open Settings: it is gone. If Settings is already open when I do either, the list follows without a reload.

**Why this priority**: The list is wrong today, which makes every per-project setting untrustworthy. Nothing else in this feature is useful on a stale list.

**Independent Test**: Add a project in the sidebar, open Settings, find it; forget it, find it gone. Run against the real orchestrator (kind e2e) and against the mock (Playwright), the former being the one that would have failed before the fix.

**Acceptance Scenarios**:

1. **Given** a connected daemon and a project not yet known, **When** I add it from the sidebar, **Then** Settings lists it with the daemon it is placed on, with no manual step.
2. **Given** a listed project placed only on one daemon, **When** I forget it in the sidebar, **Then** Settings no longer lists it.
3. **Given** a project placed on two daemons, **When** I forget it on one, **Then** Settings still lists it, placed on the other only.
4. **Given** Settings is open, **When** a project is added or forgotten (here or in another browser window), **Then** the list updates within a few seconds without a reload.
5. **Given** a project that was removed before this fix and left a stale entry, **When** the fix is installed, **Then** the stale entry is gone after the first start, and entries with stored settings are kept and marked as placed nowhere, with a way to delete them.

---

### User Story 2 - Full-screen settings with clear sections (Priority: P2)

Settings opens over the whole window, without the sidebar beside it, with a clear way back. Each section is a card with its own header, a visible border or elevation and spacing, so I see where one section starts and the next one begins. A section index lets me jump to a section.

**Why this priority**: It answers the "make it more useful, full screen, material cards" part of the request and is the frame the per-project settings need, but it changes no data.

**Independent Test**: Open Settings; check that the app navigation is not shown, the page fills the viewport, each section is a separate titled card and the way back returns to where I came from.

**Acceptance Scenarios**:

1. **Given** I am on any page, **When** I open Settings, **Then** it fills the window and the sidebar is not shown.
2. **Given** I am in Settings, **When** I use the back control or the browser's Back, **Then** I return to the page I came from.
3. **Given** a section with several groups (for example Tokens), **When** I scroll, **Then** each group is a separate card with a title and a short description, and no card's controls run into the next card.
4. **Given** a narrow window, **When** I open Settings, **Then** the cards stack in one column and the section index is reachable.
5. **Given** a keyboard or screen-reader user, **When** they move through the page, **Then** every card is a labelled region and focus order follows the visual order.

---

### User Story 3 - One card per project with everything about it (Priority: P2)

Each project is one card that holds all its settings in titled groups: repository and branch, the token it uses, Git author, Jira, the environment variables it passes, the daemons it is placed on, its default prompt and its MCP servers. Existing settings keep working and keep their values.

**Why this priority**: It turns the flat list into the place the user said was missing ("more per-project settings") and is where stories 4 and 5 live.

**Independent Test**: Open a project's card and find each existing setting in its group; change one and see it saved and the others unchanged.

**Acceptance Scenarios**:

1. **Given** a project with a Git author, a Jira connection and an allowlist, **When** I open its card, **Then** each appears in its own group with the values it had before this feature.
2. **Given** several projects, **When** I scroll, **Then** each project card shows the project name and identity in its header, and I can collapse a card.
3. **Given** a group I save, **When** the save fails, **Then** the failure shows in that group, and the other groups keep their unsaved edits.

---

### User Story 4 - A default prompt per project (Priority: P3)

I set a default prompt for a project. A new session in that project starts with it prefilled, in place of the daemon-wide default prompt. Clearing it falls back to the daemon-wide one.

**Why this priority**: A requested new setting; independent of the MCP work.

**Independent Test**: Set a prompt on a project, start a new session there and see it prefilled; start one in another project and see the daemon default.

**Acceptance Scenarios**:

1. **Given** a project with a default prompt, **When** I start a new session in it, **Then** the prompt box holds that text.
2. **Given** a project with none, **When** I start a session, **Then** the daemon-wide default is used as before.
3. **Given** a prompt with an unknown placeholder or unbalanced brace, **When** I save, **Then** it is refused with the same message as the daemon-wide default and nothing is stored.
4. **Given** two orchestrator restarts, **When** I reopen Settings, **Then** the prompt is still there.

---

### User Story 5 - MCP servers and their tokens per project (Priority: P3)

For a project I list the MCP servers its sessions may use, each with a name, an address and an upstream credential. I can enter a token once; afterwards the page shows only that one is saved, never its value. Sessions reach the server through the credential relay, so the agent never holds the token.

**Why this priority**: A requested new setting that builds on the credential relay (#2175) and needs the most work; the product is useful without it. It is planned as its own last milestone, so stories 1-4 can merge without it.

**Independent Test**: Add a server with a token to a project; reload and see "saved" with no value in the page, the saved data or the logs; start a session and see the relay serve the server with the token while the session's environment holds none.

**Acceptance Scenarios**:

1. **Given** a project, **When** I add an MCP server with a name, an address and a token, **Then** it is listed with the token shown as saved, never as text.
2. **Given** a saved token, **When** I replace it or remove it, **Then** the new state takes effect for the next session and the old value is gone.
3. **Given** a project with a server, **When** a session starts there, **Then** its tools can call the server and the request carries the credential, added by the relay.
4. **Given** a server with an invalid address or a duplicate name in the project, **When** I save, **Then** it is refused with a message and nothing is stored.
5. **Given** a credential already stored once for the orchestrator (upstream credentials), **When** I add a server to a project, **Then** I can pick it instead of entering a token again.

---

### Edge Cases

- A project placed on a daemon that is offline: still listed, marked offline; its settings are editable.
- The same repository added from two daemons: one project, two placements.
- A project added by hand (identity only) that no daemon has: stays listed, marked placed nowhere, until the user deletes it.
- Forgetting a project that holds a token mapping, secrets or MCP servers: the placement goes; the stored settings stay until the user deletes the project's entry, so adding it back finds them. Deleting asks for confirmation.
- A save racing with a forget on the same project: the user sees the project's removal, not a silent re-creation.
- Orchestrator unreachable: Settings shows a load failure with a retry, never an empty "no projects" message.
- A very long prompt, name or address: bounded and refused over the limit with a message.
- A secret appears in no list response, log, audit entry, error text, screenshot of the page or browser storage.
- Browser differences: Settings is tested in Chromium, Firefox and WebKit (the Playwright projects). All three give the same full-screen layout, the same Back/history behaviour (Back from Settings returns to the previous view, not out of the app), and a section index that stays visible (sticky) while the page scrolls and jumps to a section. WebKit's stricter storage (partitioned or cleared local storage, no persistent cookies in private contexts) must not change behaviour, and the token-leak check (no secret in browser storage, cookies or page text) runs in all three.

## Clarifications

### Session 2026-12-08

- Q: Deleting a forgotten project's entry that still holds MCP tokens: delete them too or keep them? → A: Delete them with the entry, after a confirmation naming them. _(provisional recommended answer, pending jaro)_
- Q: Does the per-project default prompt replace or append to the daemon-wide default? → A: Replace. _(provisional recommended answer, pending jaro)_

## Requirements *(mandatory)*

### Functional Requirements

**Project list in step with the sidebar**

- **FR-001**: Adding a project to a daemon (by path, by URL or by clone) MUST make it appear in the orchestrator's project registry with that daemon as its placement.
- **FR-002**: Forgetting a project on a daemon MUST remove that placement from the registry; a project left with no placement and no stored settings MUST be removed from the list.
- **FR-003**: A project left with no placement but with stored settings MUST stay listed, marked as placed nowhere, and the user MUST be able to delete it after a confirmation.
- **FR-004**: The registry MUST be reconciled with the daemons' reported projects on a daemon's connect and when the orchestrator starts, so a project added or forgotten while the orchestrator was down (or before this fix) is corrected without user action.
- **FR-005**: The Settings project list MUST refresh when a project is added or forgotten, or after at most 5 seconds of the change, while it is open; and MUST reload when the page is opened.
- **FR-006**: When the registry cannot be read, Settings MUST say so and offer a retry, and MUST NOT show the empty-list message.
- **FR-007**: The project identity Settings shows MUST be the identity the sidebar's project has, so one project is never two entries.

**Full-screen, card layout**

- **FR-008**: Settings MUST fill the window and MUST NOT show the app's sidebar; it MUST have a visible back control and the browser's Back MUST leave it.
- **FR-009**: Each section and each group inside it MUST be a card with a title, an optional one-line description, and a visible boundary (border or elevation) from its neighbours.
- **FR-010**: The page MUST have a section index that scrolls to or selects a section and marks the current one; on a narrow window it MUST remain reachable.
- **FR-011**: Each card MUST be a labelled landmark for assistive technology and keyboard focus order MUST follow the visual order; contrast MUST meet WCAG AA in the light and the dark theme.
- **FR-012**: Every string introduced MUST come from the message catalog in each shipped language; none is hard-coded.

**Per-project card**

- **FR-013**: Each project MUST have one card with titled groups for: repository and branch, token, Git author, Jira, environment allowlist, placements, default prompt and MCP servers.
- **FR-014**: A group MUST save independently, show its own busy and failure state, and keep unsaved edits of other groups on a failure.
- **FR-015**: Values stored before this feature (token mapping, repository, branch, Git author, Jira, allowlist, placements) MUST be shown unchanged after it.

**Default prompt per project**

- **FR-016**: A project MUST be able to store a default prompt, validated by the same rules as the daemon-wide default prompt, refused with the same reasons and storing nothing when refused.
- **FR-017**: A new session in a project MUST prefill its prompt from the project's default prompt when one is set, else from the daemon-wide default.
- **FR-018**: The prompt MUST be bounded in length; the limit MUST be shown and enforced.

**MCP servers and tokens per project**

- **FR-019**: A project MUST be able to hold a list of MCP servers, each with a name (unique in the project), an address, and either its own token or a reference to a stored upstream credential.
- **FR-020**: A token entered MUST be stored by the orchestrator and delivered to sessions only through the credential relay of #2175; the agent session MUST NOT receive it.
- **FR-021**: A token's value MUST NOT be returned by any read, shown after saving, written to a log or audit entry, or put in an error; the page shows only that one is saved, and the audit records the change by name.
- **FR-022**: Replacing or removing a server or its token MUST apply from the next session start and MUST remove the old value.
- **FR-023**: Servers whose address is not an HTTP or streamable-HTTP address MUST be refused (as #2175 FR-040).
- **FR-024**: Changes to a project's default prompt and MCP servers MUST be limited to the users who may change the project's other settings.

**Tests**

- **FR-025**: Each behaviour above MUST have a browser (Playwright) test that runs in the Chromium, Firefox and WebKit projects (see the browser-differences edge case), and every behaviour the orchestrator stores (the registry following add and forget, the default prompt, the MCP servers and tokens) MUST have a kind e2e on the real orchestrator; the sync fix MUST have a test that fails on the code before it.

### Key Entities

- **Registry project**: a project the orchestrator knows by identity, with name, repository, branch, token mapping, Git author, Jira, allowlist, default prompt, MCP servers and placements.
- **Placement**: a daemon (and path) a project runs on; the link between a daemon's project and a registry project.
- **MCP server entry**: name, address and a token or a reference to an upstream credential; the token is write-only.
- **Settings card**: a titled, bounded block of related settings.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a project is added or forgotten in the sidebar, Settings shows the change within 5 seconds, in 100% of runs of the real-orchestrator test.
- **SC-002**: The set of projects in Settings equals the set in the sidebar, apart from entries marked placed nowhere, after any sequence of add, clone and forget.
- **SC-003**: The sync test fails on the code before the fix and passes after it.
- **SC-004**: Every section and every group inside a project card is a labelled region (heading plus accessible name) with a visible boundary, and the project's Git author group is reachable from the section index in one action; a browser test asserts both.
- **SC-005**: Settings fills 100% of the window width on widths from 360 to 1920 px with no horizontal scroll.
- **SC-006**: A default prompt set for a project is the prefilled prompt of its next new session in 100% of runs.
- **SC-007**: A saved token's value appears in no read response, log, audit record, page text or browser storage (searched by a planted marker value) in any test.
- **SC-008**: Every new string exists in every shipped language, and the pseudo-locale check passes.

## Assumptions

- The orchestrator's registry stays the store for per-project settings; it follows the daemons' project lists, which stay the source of what exists.
- "Full screen" means Settings has no sidebar and uses the window, not the browser's fullscreen mode.
- Material cards means the app's existing Material component set and theme tokens; no new UI dependency is added.
- The MCP server list and upstream credentials reuse #2175's relay, header-style credentials and the HTTP-only transport; OAuth flows stay out of scope.
- Existing tokens (GitHub, upstream) keep their sections; this feature re-frames them as cards, adds no new kind of token.
- Out of scope: per-user (not per-project) prompts, stdio MCP servers, importing MCP configuration files, reordering projects.
- Deleting a forgotten project's registry entry also deletes the MCP tokens held for it, after a confirmation that names them (provisional recommended answer, pending the owner's confirmation).
- A project's default prompt replaces the daemon-wide default for that project's new sessions; it is not appended (provisional recommended answer, pending the owner's confirmation).
