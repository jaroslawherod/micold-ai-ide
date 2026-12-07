# Feature Specification: Finish web client follow-ups: background subagent edge cases and e2e gaps

**Feature Branch**: `claude/project-thread-sfgq18`

**Created**: 2026-12-07

**Status**: Closed 2026-12-07 — shipped in PRs #2241, #2242, #2243, #2244

**Input**: Issue #2232, jaro (2026-12-07): "do web client follow ups". Closes the "Follow-ups not done" of #2198 and the close-out gaps of #2174, and settles #2206 SC-002.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A background subagent stops showing as running when it is not (Priority: P1)

A user watching a session sees a background subagent (a spawned call that outlives its turn) marked as running. Two cases keep the mark forever although nothing runs: the CLI exits while the session is idle, and a background call is refused with an error. The user must see the run end in both.

**Why this priority**: A false "running" state misleads the user into waiting on work that is gone; it is the open defect of #2198 FR-010.

**Independent Test**: In the mock e2e, start a session with a background subagent, then (a) end the CLI while idle, (b) refuse a background call with an error result; assert the spawn row shows ended/failed, not running.

**Acceptance Scenarios**:

1. **Given** a session with a running background subagent and no turn in progress, **When** the CLI exits, **Then** the subagent row leaves the running state and shows the exit.
2. **Given** a background call whose only result is an error, **When** the result arrives, **Then** the row shows an error end state and never a running one.
3. **Given** a background call with a successful result, **When** it arrives, **Then** behaviour is unchanged (still running until its own completion).
4. **Given** two sessions in one project, one of them idle with its CLI exited, **When** the user views the other, **Then** its subagents are unaffected.

---

### User Story 2 - Keys typed into a terminal that is opening are not lost silently (Priority: P1)

Switching back to a terminal passes through an `opening` state. Keys typed then are dropped with no sign. The user must either have them delivered once the terminal is open, or be told they were not.

**Why this priority**: Every switch-back now passes through `opening`, so silent loss of input is routine.

**Independent Test**: In the mock e2e, return to a terminal held in `opening`, type keys, then let it open; assert the keys reach the terminal or a visible note says they were dropped.

**Acceptance Scenarios**:

1. **Given** a returning terminal in `opening`, **When** the user types, **Then** the keys are delivered in order once it opens, or a visible note says the input was not sent; never neither.
2. **Given** the terminal fails to open, **When** keys were typed, **Then** the failure and the unsent input are both visible.

---

### User Story 3 - A worktree picked in the phone drawer is kept (Priority: P1)

Below 600 px a user picks a worktree in the modal drawer; when the drawer closes the choice is lost. The pick must survive the close (bug).

**Why this priority**: A confirmed bug on the primary phone path: the user's choice vanishes.

**Independent Test**: In a 390 px viewport e2e, open the drawer, pick a worktree, let the drawer close, assert the picked worktree is the one shown and used. Per the project rule each `?session=` push remounts the home page, so the pick must live in the existing module store, not page state.

**Acceptance Scenarios**:

1. **Given** the phone layout and the drawer open, **When** the user picks a worktree, **Then** after the drawer closes the worktree is still selected and a new session starts in it.
2. **Given** the user picks then dismisses the drawer by Escape or backdrop, **When** it closes, **Then** the pick is kept the same way.
3. **Given** a window above 600 px, **When** the user picks a worktree, **Then** behaviour is unchanged.

---

### User Story 4 - Shortcuts and layout hold in the cases the e2e never reached (Priority: P2)

Behaviour that exists but has no e2e: right-to-left mirroring of drawer, rail, breadcrumb, FAB and resize handle; Alt+N with no daemon online; `?` and Alt+N typed into the xterm terminal.

**Why this priority**: Nothing guards these today; a regression would ship unseen. Where a case proves broken, it is fixed with its test.

**Independent Test**: Each case has its own e2e that fails when the behaviour is removed.

**Acceptance Scenarios**:

1. **Given** an RTL locale, **When** the layout renders, **Then** drawer, rail, breadcrumb, FAB and resize handle sit mirrored (asserted by position).
2. **Given** no daemon online, **When** the user presses Alt+N, **Then** a clear no-daemon state shows and no session is created.
3. **Given** focus in the xterm terminal, **When** the user types `?` or presses Alt+N, **Then** the keys reach the terminal and neither the shortcut sheet nor the New session action fires.

---

### User Story 5 - Settings has the drawer the rest of the app has (Priority: P2)

On the Settings page the navigation drawer is missing, so a user cannot move to a session or project without leaving by the back route.

**Why this priority**: A known gap in the layout parity of #2174.

**Independent Test**: In the mock e2e open Settings at desktop and phone widths; assert the drawer shows and moves to a session.

**Acceptance Scenarios**:

1. **Given** the Settings page at desktop width, **When** it loads, **Then** the drawer is present and a session in it opens on click.
2. **Given** the phone width, **When** the user opens the drawer from Settings, **Then** it behaves like the home drawer (including User Story 3).

---

### User Story 6 - Test debt of #2174 is paid (Priority: P3)

The open TDD items T125-T129 and the missing conformance check (M4a Review B) are closed: pre-feature red evidence for M4a/M4b, a rendered-view wait instead of `waitForTimeout(300)` in md3.spec, value assertions in place of vacuous `toBeTruthy`, a deterministic latency test, and Firefox/WebKit results.

**Why this priority**: Quality debt, no user-visible change; the flaky and vacuous tests weaken every later PR.

**Independent Test**: The named tests pass three runs in a row, and the md3 spec has no fixed sleep.

**Acceptance Scenarios**:

1. **Given** md3.spec, **When** it runs, **Then** it waits on a rendered signal, not a timer.
2. **Given** the latency test, **When** it runs 10 times, **Then** it passes every time.
3. **Given** AppShell, sessionHeader and SettingsPage tests, **When** a target element is wrong, **Then** the assertion fails on its value, not only on absence.
4. **Given** M4a, **When** a fresh reviewer checks the milestone against its tasks and files, **Then** the verdict is recorded.
5. **Given** T125 and T129 of #2174, **When** the close PR is opened, **Then** it links the red evidence (or the recorded reason it cannot be run) for the M4a C6 and M4b C7 tests, and the Firefox and WebKit CI results for SC-004 and SC-008.

---

### User Story 7 - The real-account Auto mode check is as automated as possible (Priority: P3)

#2206 SC-002 needs a real account and the real classifier. Automate whatever can run without one; give jaro exact manual steps for the rest.

**Why this priority**: Closes the last open success criterion of #2206.

**Independent Test**: A reader with a real account follows the steps and records the result; the automated part runs in CI without an account.

**Acceptance Scenarios**:

1. **Given** no real account, **When** the automated part runs, **Then** it covers the hand-over path and the card count, and the remainder is listed as manual.
2. **Given** the manual steps, **When** jaro follows them, **Then** the expected counts (0 cards for routine requests, 1 for a handed-over one) are stated.

### Edge Cases

- Empty input: a background spawn with no result at all stays running until the CLI exit or its own end.
- Failure: CLI exit during a turn keeps its existing handling; exit while idle is the new path.
- Concurrency (Principle II): two sessions, one exited, one live; state is per session.
- Reload or `?session=` remount: end state (derived from the transcript) and picked worktree (module store) survive.
- Browsers (Principle VI): the new e2e run on Chromium, Firefox and WebKit; the xterm case is the one most likely to differ.
- i18n: any new string (no-daemon note, unsent-input note, error end state) exists in en and pl.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A background subagent MUST leave the running state when its session's CLI exits while no turn is in progress.
- **FR-002**: A background call whose only result is an error MUST end its run in an error state and MUST NOT show as running.
- **FR-003**: Keys typed while a returning terminal is opening MUST be delivered once it opens, or a visible note MUST say they were not sent. If the terminal fails to open, the failure and a note that the typed input was not sent MUST both be visible.
- **FR-004**: Below 600 px a worktree picked in the modal drawer MUST remain selected after the drawer closes by any route.
- **FR-005**: The Settings page MUST show the navigation drawer, with the same behaviour as the home page's, at desktop and phone widths.
- **FR-006**: With no daemon online, Alt+N MUST show a no-daemon state and create no session.
- **FR-007**: In the xterm terminal, `?` and Alt+N MUST reach the terminal and MUST NOT open the shortcut sheet or start a new session (the terminal counts as a text field under #2174 FR-031 and FR-033, which limit Alt+N to outside text fields), pinned by e2e.
- **FR-008**: In RTL, drawer, rail, breadcrumb, FAB and resize handle MUST appear mirrored. Checkable outcome: their positions under `dir=rtl` are asserted mirrored in the browser; if react-native-web cannot mirror, a style-level test is the pin and the reason is recorded in the spec's close-out.
- **FR-009**: Every fix above (FR-001 to FR-005) MUST ship with an e2e that fails without the fix; FR-006 to FR-008 pin existing behaviour and their e2e fails when the behaviour is removed.
- **FR-010**: T125-T129 of #2174 MUST be closed as in User Story 6, and M4a's conformance review recorded. T125: the M4a C6 and M4b C7 tests are run in a worktree at 40c0eec and 4e241b2, the assertion failures recorded in #2174's `tdd/cycle-log.md`, or the reason they cannot be run recorded. T129: the Firefox and WebKit CI results for SC-004 and SC-008 of #2174 are recorded with links in the close PR.
- **FR-011**: SC-002 of #2206 MUST have an automated part for what needs no real account and written manual steps for the rest.
- **FR-012**: New user-visible strings MUST exist in en and pl.

### Key Entities

- **Spawn run**: a background subagent of a session, with a state (running, ended, error, exited).
- **Content entry**: a transcript item; gains an error flag from the daemon result.
- **Terminal view state**: `opening`, open or failed, plus input typed meanwhile.
- **Worktree pick**: the drawer selection, held in a module store.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In both FR-001 and FR-002 cases, 0 background subagent rows show running after the event.
- **SC-002**: 0 keystrokes are lost silently in an opening terminal over the e2e cases.
- **SC-003**: The phone drawer pick is retained in 100% of the e2e close routes (pick, Escape, backdrop).
- **SC-004**: Each of FR-001 to FR-008 has at least one e2e that fails when the fix (FR-001 to FR-005) or the pinned behaviour (FR-006 to FR-008) is removed.
- **SC-005**: The latency and md3 tests pass 10 and 3 consecutive runs respectively.
- **SC-006**: The #2206 SC-002 steps are in the repo and jaro can run them in under 15 minutes.

## Assumptions

- The daemon keeps no exit marker outside a turn; the client derives the exit from session state it already sends, or the plan adds a small daemon idle-exit signal if that is not enough (resolved in plan).
- RTL e2e is feasible by setting the locale direction in the page; if react-native-web cannot mirror, the case is pinned at the style level and the reason recorded. FR-006 to FR-008 describe existing behaviour: there is no fix to revert, the test fails when the behaviour is removed.
- The real classifier cannot run in CI; the automated part is the stand-in CLI.
- Work proceeds in 4 milestones (see plan.md): M1 FR-001, FR-002; M2 FR-003 to FR-005; M3 FR-006 to FR-008; M4 FR-010, FR-011 with the M4a check.

## Out of Scope

- New client features beyond the listed gaps; Rust changes beyond carrying `is_error` and, only if the plan needs it, a small daemon idle-exit signal (the plan resolves it as a daemon note, with the insights count and requested-stop handling that needs: research R1; a client-only derivation was rejected there).
- Replacing the mock e2e harness; running a real classifier in CI.
