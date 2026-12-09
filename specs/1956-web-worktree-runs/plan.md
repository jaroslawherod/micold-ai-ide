# Implementation Plan: Web client worktree runs

**Branch**: `feat/1956_triage-web-pr-jira-usage` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1956-web-worktree-runs/spec.md` (issue #1956, part of #1722 FR-040).

## Summary

A per-worktree **Runs screen** in the web client that splits the worktree's sessions into running in
parallel (working, waiting) and not running (idle, error, stopped), shows kind, state and effort on
each row, and opens or ends a session. It is reached from a **parallel-count badge** (shown at two or
more running sessions) on the Overview card and the sidebar worktree row. It is client-only (FR-010):
it reads the snapshot the client already holds and adds one pure grouping module, one screen, one
shared badge, one history key (`?runs=<location>`) and English and Polish text. Ending reuses
`EndSessionDialog`; opening reuses the existing `openSession`. No daemon, orchestrator or protocol change.

## Technical Context

**Language/Version**: TypeScript (strict), React Native + react-native-paper + Expo Router, run as the web client (`apps/client`).

**Primary Dependencies**: existing only: `@micold/protocol` (`Snapshot`, `Session`, `SessionState`), `zustand` snapshot store, `expo-router`, `react-native-paper`. No new dependency.

**Storage**: N/A. State derives from the in-memory snapshot; the only persisted bit is the browser history entry (URL query).

**Testing**: Jest + React Native Testing Library in `apps/client/tests/`; Playwright smoke in `apps/client/e2e`; `mise run gate`.

**Target Platform**: web client in current Chromium, Firefox, Safari; phone and desktop widths.

**Project Type**: web/mobile client feature (one app, `apps/client`).

**Performance Goals**: a state change shows within 2 s of the sidebar (SC-002): same snapshot store, no extra fetch; grouping is O(sessions of one worktree).

**Constraints**: card session lines stay fixed-height (FR-007); no new network call; offline-daemon sessions never count as running (FR-006).

**Scale/Scope**: dozens of sessions on one worktree; one new screen, one badge component.

## Constitution Check

*GATE: passes before Phase 0; re-checked after Phase 1 design (still passes).*

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS | Decision logic (grouping, count, availability, history key) is in render-free `features/runs/runs.ts` and `history.ts`, tested Red first. Screen and badge get component tests first. The `index.tsx` wiring has a branch, so it gets an `app` test; the glue exception is not used. |
| II. Multi-Session | PASS | Reads per-session state only; no new shared state; ending uses the session-scoped `endSession`. |
| III. Worktree Integration | PASS | Keyed by `LocationId` (worktree or Default); creates, renames and removes no worktree. |
| IV. Local-First | PASS | No service, storage or transmission; works wherever the snapshot does. |
| V. TS + RN client, Rust core | PASS | Uses existing generated `@micold/protocol` types only; `SessionState` is a closed union, grouping is an exhaustive `switch` with `assertNever`, so a new state fails to compile. |
| VI. Linux daemons, web reach | PASS | No browser-specific code; the existing Playwright suite plus quickstart §B cover the three engines; keyboard and screen-reader via `Pressable` roles as on the Overview. |
| VII. Documentation | PASS | `docs/user-guide/web-client.md` gains a Runs section in the same change. |
| VIII. Reusable UI | PASS | New `RunCountBadge` and `RunRow` go into `components/`, the badge used by card and sidebar row; reuses `StateIndicator`/`stateLabel`; typed props objects. |

## Project Structure

### Documentation (this feature)

```text
specs/1956-web-worktree-runs/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/ui-contract.md
└── tasks.md            # next unit
```

### Source Code

```text
apps/client/
├── app/(app)/index.tsx                      # EDIT: runsOf branch, openRuns, level `runs:<id>`
├── src/features/navigation/history.ts       # EDIT: `runs` key (?runs=<location>), parent = list
├── src/features/runs/runs.ts                # NEW: worktreeRuns(), parallelCount() (pure)
├── src/features/runs/RunsView.tsx           # NEW: the screen (two groups, scope note, end dialog)
├── src/components/RunCountBadge.tsx         # NEW: shared count badge
├── src/components/RunRow.tsx                # NEW: one run row (name, kind, state, effort, open, end)
├── src/components/OverviewCard.tsx          # EDIT: badge in header corner, `onOpenRuns`
├── src/components/LocationRow.tsx           # EDIT: badge in WorktreeRowContent, `onOpenRuns`
├── src/features/sidebar/Sidebar.tsx         # EDIT: pass count and onOpenRuns to the row
├── src/features/overview/Overview.tsx       # EDIT: pass onOpenRuns to cards
├── src/i18n/en.json, pl.json                # EDIT: `runs.*` keys
packages/protocol/src/mock/fixture.ts        # EDIT: one worktree with 2 working, 1 waiting, 1 idle, 1 error, 1 stopped session (mock only)
└── tests/runs/                              # NEW; plus extend tests/navigation, overview, sidebar, app
docs/user-guide/web-client.md                # EDIT: Runs section
```

**Structure Decision**: all work in `apps/client`; grouping is a render-free module beside the other
feature modules (`overview/triage.ts` is the pattern), so it is unit-tested without React.

## Requirement map

| Req | Where |
|---|---|
| FR-001 | `runs.ts` `worktreeRuns` over `snapshot.sessions` filtered by `locationId`; `RunsView` |
| FR-002 | `runs.ts` running predicate (exhaustive switch); two groups in `RunsView`; error row distinct (data-model *Run*) |
| FR-003 | `RunRow`: name via `sessionLabel`, kind, `StateIndicator`, effort when present |
| FR-004 | `RunsView` reads `useSnapshot`; keeps no copy of sessions |
| FR-005 | `RunRow` open -> `openSession`; end -> `EndSessionDialog` (the session screen's dialog) |
| FR-006 | `Run.available` (daemon not offline, `reachable !== false`); row disabled, never counted |
| FR-007 | `RunCountBadge` on card header and `WorktreeRowContent`, `parallelCount >= 2`; card lines untouched; history key `runs` |
| FR-008 | `runs.scope` note in `RunsView` (contract) |
| FR-009 | `en.json` + `pl.json` `runs.*`; NEW parity test in `tests/i18n/catalog.test.ts` (existing test only checks Polish ids exist in English) |
| FR-010 | no change under `crates/`, no wire or protocol type change; only the mock fixture in `packages/protocol/src/mock/fixture.ts` gains one six-session worktree |
| FR-011 | `Pressable` roles, labels, `useFocusRing`, scrolling list; narrow-width test |
| SC-004 | test over every state x reachable combination: each session in exactly one group |
| SC-005 | test that no `runs.*` message mentions sandbox or provider history as shown content |

## Test strategy

| Layer | Tests (written first) |
|---|---|
| Core unit (`tests/runs/runs.test.ts`) | grouping for every state; unavailable never counted; threshold 2; order follows Overview urgency; SC-004 exhaustiveness |
| Client unit (`tests/navigation`) | `?runs=` parse, open, up -> list, exclusive with session and changes |
| Component (`tests/runs`, `tests/overview`, `tests/sidebar`) | RunsView groups; empty state with new-session action; live move on snapshot change; end confirm flow; offline row disabled; vanishing session; badge hidden below 2; badge press opens runs, not Changes, and the sidebar badge opens Runs without selecting the row (D4); scope note always shown (FR-008); no `runs.*` text mentions sandbox state or provider history (SC-005); attention marker shown as on the Overview; narrow-width single column (FR-011) |
| i18n (`tests/i18n/catalog.test.ts`, NEW case) | every `runs.*` id exists in both en and pl, with a minimum count (FR-009) |
| Geometry gates | `tests/overview/layout.test.tsx` extended: card height equal with and without badge |
| App wiring (`tests/app`) | home screen renders RunsView for `?runs=`; unknown location falls back to the list |
| Quickstart §B visual pass | three engines, phone width, keyboard path, screen reader labels |

## Complexity Tracking

No violations.
