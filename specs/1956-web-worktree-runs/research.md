# Research: Web client worktree runs

## D1. Where grouping logic lives
**Decision**: new render-free `features/runs/runs.ts`, pure functions over `Snapshot`.
**Rationale**: Principle I needs the decision logic testable without React; `overview/triage.ts` is the established pattern and `triageGroup` already ranks urgency, reused for in-group order (spec edge case).
**Rejected**: logic inside `RunsView` (untestable without rendering); extending `triage.ts` (card/board oriented, memoised per board, not per worktree).

## D2. Running definition
**Decision**: running = `working` or `waiting`; everything else not running. The `attention` flag does not move a session (spec edge case).
**Rationale**: matches spec Assumptions; `needsYou` also counts `attention`, so it is used for order only, not grouping.
**Rejected**: reusing `triageGroup` groups (needs-you would pull idle-with-attention sessions into the running group).

## D3. Navigation: URL history key
**Decision**: add `runs=<LocationId>` to `HomeView` in `navigation/history.ts` beside `changes`; mutually exclusive with `session` and `changes`; up goes to the list.
**Rationale**: the Runs view is a screen of its own (clarification); Back/Forward, the phone back arrow and reload then work as they do for Changes. Opening a session from it pushes `?session=`, so Back returns to Runs.
**Rejected**: local component state in `index.tsx` (breaks Back and reload); a new expo-router route file (the home screen owns view switching by query; a second route forks that).

## D4. Badge placement and hit area
**Decision**: `RunCountBadge` is a small `Pressable` sibling above the card's full-card open-Changes button, in the header's top-right corner, so no button nests in another (the card's existing rule). In the sidebar it sits at the trailing edge of `WorktreeRowContent` and handles its own press without selecting the row.
**Rationale**: FR-007 keeps existing actions unchanged and lines fixed-height; the header has room (name and branch are single-line).
**Rejected**: a card action row (changes card height, breaks the fixed-geometry rule); making the whole card open Runs (changes an existing action).

## D5. End action
**Decision**: reuse `features/session/EndSessionDialog` with `daemon = project.daemonId`; End offered only on running, available rows. Ending an already stopped session: the snapshot is the source of truth, the row shows stopped.
**Rationale**: FR-005 and SC-003 need the same confirmation and no extra steps; the dialog already maps errors via `errorKeyOf`.
**Rejected**: a new confirm component (duplicate; Component-reuse gate).

## D6. Unavailable runs
**Decision**: `available = daemon.status !== "offline" && session.reachable !== false`. An unavailable run stays in the group of its last known state, flagged `unavailable`, excluded from the count, with open and end disabled.
**Rationale**: FR-006 and the edge case; no session disappears (SC-004); the Overview already leaves offline daemons out of counts.
**Rejected**: hiding them (violates "stay listed").

## D7. Sandbox status and provider history
**Decision**: not built; FR-008 and SC-005 only require the view not to claim them. No daemon work.
**Rejected**: adding sandbox status or provider history through the daemon (violates FR-010, out of the narrowed scope).

## D8. Terminal sessions
**Decision**: `kind === "terminal"` shows kind and state, omits effort (absent in the data); counts as running when `working`/`waiting` like any other.
**Rejected**: hiding terminal sessions (they are runs too); showing a placeholder effort (invents data).
