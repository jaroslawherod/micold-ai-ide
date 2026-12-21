# Feature Specification: Web client worktree runs

**Feature Branch**: `feat/1956_triage-web-pr-jira-usage`

**Created**: 2026-12-08

**Status**: Draft

**Input**: Issue #1956, "web client: sandbox status, session history and parallel runs", narrowed after checking the code. Part of #1722 (FR-040, remaining rows), milestone M6.

## Scope after verification

Checked against the code on 2026-12-08:

- **Already shipped, out of scope**: PR and issue/Jira badges, plan usage, setup output.
- **Sandbox status: not specified.** The daemon exposes no sandbox container state to clients. The container lifecycle belonged to the retired desktop host app, and a daemon is described to clients only by its status, kind, capabilities and certificate. Showing running, stopped or failed needs a new daemon contract, which is a separate piece of work (see Follow-ups).
- **Past sessions the daemon no longer tracks: not specified.** Sessions found only in the AI provider's own stores are listed through an agent tool, not through anything the web client reads. Showing them needs a new daemon contract (see Follow-ups).
- **What remains and is supportable**: the web client already receives every worktree's sessions, each with its state, kind, effort and reachability. The sidebar lists them, and each Overview card shows every session of its worktree with its state, most urgent first (needs you, errors, working, idle and stopped), each line opening its session; offline daemons are left out of the counts. What is **not** there today: an explicit running-in-parallel versus not-running split for one worktree, the session's kind and effort on that line, an end action next to it, and a parallel count on the worktree's row and card. Those are the new part; they are delivered as a Runs screen reached from a count on the card and row, not by growing the card (FR-007).

## Clarifications

### Session 2026-12-08

- Q: Is the Runs view its own screen, or an extension of the Overview card? → A: Its own screen, reached from the parallel-count badge on the card and the sidebar row; the card only gains the count. Reason: the card's session lines are fixed-height by design, and the app has no worktree page to extend, so adding split, kind, effort and end action to the card would crowd it. _(agent-resolved: spec.md#Scope after verification, spec default)_
- Q: Is the feature worth building given the card already lists sessions with state? → A: Yes, narrowly: it needs no daemon change (FR-010) and adds the parallel split, kind/effort and end action the card lacks. Sandbox status and provider-history stay out as follow-ups. _(agent-resolved: spec.md#Scope after verification)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See a worktree's runs at a glance (Priority: P1)

A user working a worktree with several agent sessions opens that worktree's Runs view (the new split, kind, effort and end action over what the Overview card already lists). It shows the sessions running in parallel now (working or waiting for the user) in one group, and the sessions that are idle, errored or stopped in another, each with its name, kind, state and effort.

**Why this priority**: it is the whole value of the row: telling live parallel work from finished work without scanning a mixed list.

**Independent Test**: with a worktree holding sessions in every state, open its Runs view and check each session sits in the right group with its details.

**Acceptance Scenarios**:

1. **Given** a worktree with two working sessions, one waiting, one idle and one stopped, **When** the user opens its Runs view, **Then** the first group lists the working and waiting sessions and the second lists the idle and stopped ones.
2. **Given** a session in the error state, **When** the view is open, **Then** it appears in the second group, marked as an error and distinguishable from idle and stopped.
3. **Given** a worktree with no sessions, **When** the user opens the view, **Then** it says there are no runs and offers to start a session.
4. **Given** the view is open, **When** a session changes state (a working one finishes), **Then** it moves to the other group without a reload.

---

### User Story 2 - Act on a run from the view (Priority: P2)

From the Runs view the user opens a session's transcript, or ends a running one, with the same actions the sidebar offers.

**Why this priority**: a view you can only look at sends the user back to the sidebar.

**Independent Test**: open a session and end another from the Runs view; check the result matches doing the same in the sidebar.

**Acceptance Scenarios**:

1. **Given** the Runs view, **When** the user picks a session, **Then** its transcript opens.
2. **Given** a running session, **When** the user ends it, **Then** it asks for the same confirmation as elsewhere, and on confirming moves to the second group.

---

### User Story 3 - Parallel count on the worktree (Priority: P3)

A worktree's sidebar row and Overview card show how many of its sessions run in parallel (two or more), and selecting it opens the Runs view.

**Why this priority**: a convenience over reaching the view from the sidebar alone.

**Independent Test**: start and finish sessions in a worktree and watch the count follow.

**Acceptance Scenarios**:

1. **Given** a worktree with three running sessions, **When** the user looks at its row and card, **Then** both show a count of 3.
2. **Given** the count, **When** the user selects it, **Then** the Runs view opens, while selecting the rest of the card still opens Changes.
3. **Given** one or no running session, **When** the user looks at the row, **Then** no count is shown.

---

### Edge Cases

- A daemon goes offline: its sessions stay listed, marked unavailable, and cannot be opened or ended until it returns. They are not counted as running in parallel.
- A session with no custom name is shown by the same fallback name the sidebar uses.
- Terminal sessions appear with their kind and state but without agent-only details such as effort.
- Many sessions (dozens) on one worktree: the view stays usable and scrolls.
- A session removed (deleted from another client or the sidebar, or forgotten by the daemon) while the view is open leaves the view at once, without an error. A session merely ended moves to the second group.
- The view is reached from the count, which shows at two or more running sessions. A worktree with fewer, or none, is reached only by reload, Back/Forward, or when its count falls while the view is open; the empty state (User Story 1, scenario 3) and the one-running case are shown there. No other entry point is added.
- The project's Default location (not a worktree) gets the same count and view, labelled with its existing Default name and never called a worktree.
- The first group is titled "Running in parallel" and lists every working or waiting session, even when only one is running; the count badge, not the group, applies the two-or-more rule.
- Ending a session that has already stopped on its own is a no-op that shows it as stopped, not an error.
- The view, the group moves and the end confirmation behave the same in Chromium, Firefox and Safari.
- A session with the attention flag but not waiting is grouped by its state alone (working stays running; idle stays not running); the attention flag is shown as it is on the Overview. Order within the groups follows the Overview's urgency order.
- The view must make clear that it lists only sessions the daemon currently tracks, not older history.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The client MUST offer, for each worktree, a Runs view listing all its sessions known from the data the client already receives.
- **FR-002**: The view MUST split sessions into running in parallel (working, waiting) and not running (idle, error, stopped), and MUST keep error visibly distinct from idle and stopped.
- **FR-003**: Each session row MUST show its name, kind and state, and its effort when it has one.
- **FR-004**: The view MUST update as session states change, without a reload.
- **FR-005**: The user MUST be able to open a session's transcript, and end a running session, from the view, with the same confirmation as in the sidebar.
- **FR-006**: Sessions of an unreachable daemon MUST be shown as unavailable, MUST NOT be openable or endable, and MUST NOT count as running.
- **FR-007**: A worktree's sidebar row and Overview card MUST show the number of its parallel running sessions when it is two or more. Selecting that count MUST open the Runs view; the row's and card's existing actions (pick the worktree, open Changes) MUST stay unchanged. The Runs view is a screen of its own, reached only from that count; the Overview card keeps its fixed-height session lines and gains only the count, and the sidebar keeps its list.
- **FR-008**: The view MUST say that it lists sessions the daemon currently tracks, so the lack of older history and of sandbox state is not mistaken for an empty past.
- **FR-009**: All new text MUST exist in English and Polish.
- **FR-010**: The feature MUST NOT require any change to the daemon or the client-daemon protocol.
- **FR-011**: The view MUST be usable by keyboard and by screen reader, and on narrow (phone) screens, as the rest of the client is.

### Key Entities

- **Run**: a session seen from a worktree; its name, kind, state, effort and whether its daemon is reachable.
- **Worktree runs**: the grouping of a worktree's runs into running in parallel and not running, with the parallel count.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user can tell how many sessions of a worktree are running in parallel, and which, within 5 seconds of opening its view.
- **SC-002**: A session's change of state shows in the view within 2 seconds of the sidebar showing it.
- **SC-003**: Opening a session or ending one from the view takes no more steps than doing it from the sidebar.
- **SC-004**: Every session of a worktree appears in exactly one group in 100% of tested state combinations.
- **SC-005**: Nothing in the view or in the released text claims to show sandbox state or provider-side past sessions.

## Assumptions

- The data the client already receives lists every session the daemon tracks, including stopped ones, until the daemon forgets them.
- Existing open, end and confirmation behaviour is reused as is.
- "In parallel" means two or more sessions of one worktree in the working or waiting state at once.

## Follow-ups (not in this spec)

- Sandbox status in the web client: needs the daemon to report its sandbox state first. Needs its own issue.
- History of past sessions from the AI provider's stores: needs the daemon to offer that list to the web client. Needs its own issue.
