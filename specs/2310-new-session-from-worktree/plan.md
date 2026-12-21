# Implementation Plan: New Session From a Worktree, and a Redesigned Worktree Picker

**Branch**: `claude/project-thread-bn8a5w` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/2310-new-session-from-worktree/spec.md`

## Summary

Client-only change (no daemon, protocol or Rust change; spec Assumptions). The New session dialog
becomes two steps, Picker and Details (spec Terms). Details is the form fixed to one worktree:
header, segmented agent row, permission-mode dropdown, optional First prompt for every agent. Picker
is the redesigned list: search, Recent, project groups, session counts, status, pinned selection,
keyboard. A worktree row in the sidebar gets a "New session" icon action beside *Changes* that opens
the dialog on Details. The row action and the Details step ship first (M1, the P1 stories, with the
current flat list kept as the Picker step); the redesigned Picker follows (M2, P2).

Approach: split `NewSessionDialog.tsx` (260 lines, one component) into a thin step owner plus
`NewSessionDetails.tsx` and `NewSessionPicker.tsx`, with all list logic (usable, live, Recent,
grouping, filter, preselection, pinning) in a pure module `worktreeChoices.ts` that jest covers
branch by branch. Two shared primitives are added under `components/` (Principle VIII):
`SegmentedChoice` and `SelectField`.

## Technical Context

**Language/Version**: TypeScript, React Native 0.8x via Expo web export (apps/client); no Rust.

**Primary Dependencies**: react-native-paper (`Menu`, `Dialog`, `Searchbar`, `TextInput`, `Text`),
`@micold/protocol` types (`Location`, `Project`, `NewSessionKind`, `PermissionMode`), existing
`useSnapshot`, `usePickedWorktree`, `useRequest`, `useT` and `AppDialog`.

**Storage**: N/A. No persisted state; Recent holds one worktree derived from selection (Assumptions).

**Testing**: jest + @testing-library/react-native (`apps/client/tests/**`, the only layer CI diff
coverage counts); Playwright against the mock export (`apps/client/e2e/*.spec.ts`, chromium, firefox,
webkit); kind stack e2e (`apps/client/e2e/stack`) is only updated, see Test strategy.

**Target Platform**: web (Chromium, Firefox, Safari), phone-width included; native shares the
components.

**Project Type**: client app inside a monorepo (Rust daemons/orchestrator untouched).

**Performance Goals**: filtering and arrow movement over hundreds of worktrees stay one render;
`worktreeChoices` is pure and memoised on `(snapshot, connection)`.

**Constraints**: Details fits 1280x720 without scroll (FR-015, SC-002); all colours from theme tokens
(FR-017); every string in `en.json` and `pl.json` (the shipped locales, `REAL_LOCALES`) plus pseudo.

**Scale/Scope**: about 3 new component files, 1 pure module, 2 shared primitives, edits to
`LocationRow.tsx`, `Sidebar.tsx`, catalogs; about 15 existing specs touched for the extra Next press.

## Constitution Check

| Principle | Verdict | Note |
|---|---|---|
| I. Test-First | PASS | Each task pair is test then code; the Playwright specs of both milestones are written first and fail on today's main (Test strategy). |
| II. Multi-Session Support | PASS | The dialog creates nothing until Start; a start creates exactly one session in the fixed worktree; dialog state is per dialog instance (FR-016, Edge Cases). |
| III. Worktree Integration | PASS | The feature makes the worktree the unit of choice; "+ New worktree…" reuses the app-owned flow; project root stays the sanctioned Default. |
| IV. Local-First Storage | PASS | No storage, no network beyond the existing orchestrator calls (`listProviders`, `getSettings`, `createSession`). |
| V. TS + RN client, Rust core | PASS | UI only, through the generated protocol types; invalid states made unrepresentable with a `Step` union and a `PickerEntry` union (data-model.md). |
| VI. Linux daemons, web reach | PASS | The segmented row and dropdown are keyboard and touch operable; chromium/firefox/webkit run the new mock specs; phone viewport case included. |
| VII. Documentation | PASS | `docs/user-guide/web-client.md` Start section (lines about 292-300, 405-412) and the tutorial step at line 134 rewritten in the same milestone as the behaviour. |
| VIII. Reusable UI foundation | PASS | `SegmentedChoice` and `SelectField` are shared components with typed props objects; the row action reuses `IconAction`; rows reuse `Choice` styling tokens. |

Complexity Tracking: none.

## Project Structure

### Documentation (this feature)

```text
specs/2310-new-session-from-worktree/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/client-ui.md
└── tasks.md            # /speckit-tasks, not this command
```

### Source Code (all paths under `apps/client/`)

```text
src/features/session/
├── NewSessionDialog.tsx      # edit: owns `Step`, providers/settings load, start(); renders Picker or Details
├── NewSessionDetails.tsx     # new (M1): header + Change, agent row, mode select, first prompt, failure
├── NewSessionPicker.tsx      # new (M1 minimal flat list from today's code; M2 redesign)
└── worktreeChoices.ts        # new (M1: choices/usable/live; M2: recent, groups, filter, pinning)
src/components/
├── SegmentedChoice.tsx       # new (M1): one-of-N row, role=radiogroup, arrow keys
├── SelectField.tsx           # new (M1): dropdown over Paper Menu, hint under the value
├── LocationRow.tsx           # edit (M1): `onNewSession` prop, IconAction `location-new-session`
└── PickerRow.tsx             # new (M2): picker row (name, branch, count, status) 
src/features/sidebar/Sidebar.tsx   # edit (M1): pass onNewSession when live and usable; open dialog with locationId
src/i18n/en.json, pl.json          # edit (M1, M2)
tests/session/ tests/components/ tests/sidebar/  # see Test strategy
e2e/*.spec.ts, e2e/stack/*.spec.ts # see Test strategy
docs/user-guide/web-client.md      # edit (each milestone)
```

**Structure Decision**: keep the dialog in `features/session` (it is session creation), put the two
primitives in `components/` where `Choice`, `ChoiceChip`, `OverflowMenu` live, keep the pure list
logic beside the dialog so `NewSessionDialog` stays orchestration only. `NewSessionDialog`'s props
are unchanged: `locationId` (a worktree the dialog is for) already means "fixed to this one", so the
row action passes `locationId` and the dialog opens on Details; with no `locationId` it opens on
Picker. A just-created worktree not yet in the feed shows the waiting message and moves to Details
when it arrives (existing `pending` logic, kept).

## Requirement map

| FR | Where |
|---|---|
| FR-001 | `LocationRow.tsx` `WorktreeRowContent` shows `location-new-session` when `onNewSession`; `Sidebar.tsx` passes it iff `liveOf(row.key)` and `isUsable(location)` (`worktreeChoices.ts`); root Default rows are the same row kind |
| FR-002 | `IconAction` label `session.new.rowAction` `{name}`, rendered before `location-changes` so it is the row's first action; `tabbable={false}`, and TreeView's Shift+F10 / ContextMenu handler (`TreeView.tsx:210`) focuses only the first action, so first position makes it reachable (research.md R1); Enter/Space via the pressable |
| FR-003, FR-004 | `NewSessionDialog` initial `Step`: `locationId ? details : picker` |
| FR-005 | `worktreeChoices.filterChoices` (case-insensitive over project, worktree title, branch); `Searchbar` in Picker |
| FR-006 | `worktreeChoices.pickerModel` (recent, preselection fallback chain, groups, no repeat) |
| FR-007 | `PickerRow` shows `locationTitle`, branch, session count, status; `selectable=false` for unusable |
| FR-008 | `pickerModel` keeps the `pinned` entry; `moveSelection` skips it; Next disabled, pinned-row text `session.new.unavailable` (M2, `PickerRow`); the Details step shows `session.new.locationGone` |
| FR-009 | `NewSessionPicker` link `session.new.newWorktree`; the dialog closes and calls new optional prop `onNewWorktree(project)`; the hosts that render the dialog (`app/(app)/index.tsx`, `app/(app)/settings.tsx`, `Sidebar`) open `NewWorktreeDialog`; link hidden when `onNewWorktree` is absent or no project is selected or only (research.md R6) |
| FR-010 | `moveSelection` (Down/Up over visible, selectable, display order, Recent first), Enter/Next set `Step` |
| FR-011 | `NewSessionDetails` header (`session.new.header`), Change `Pressable` sets `Step` to picker with `picked` kept |
| FR-012 | `SegmentedChoice` with providers then Terminal; default kind and `kindKnown` logic moved unchanged from today's dialog |
| FR-013 | `SelectField` of `PERMISSION_MODES`; Bypass opens `BypassConfirmDialog` (kept); hint of the selected mode shown |
| FR-014 | `offersPrompt = kind !== TERMINAL` (drops today's `firstPrompt !== undefined && ... === locationId` gate); prefill effect unchanged |
| FR-015 | Details layout: no `ScrollArea` wrapper at normal size; compact spacing tokens; asserted by the 1280x720 mock spec |
| FR-016 | `start()` unchanged call shape (`createSession(where, kind, options)`); failure shown on Details |
| FR-017 | catalog keys in `en.json` and `pl.json`; colours from `useTheme()` and `tokens.generated`; light/dark axe in mock spec |

## Test strategy

Layers: jest client (the diff-coverage layer), Playwright mock (behaviour in a real browser), kind
stack (real daemon), quickstart visual pass. No core/Rust tests: no Rust changes.

**Jest (every branch; CI diff coverage counts only jest)**

- `tests/session/worktreeChoices.test.ts` (pure): live vs stale vs offline daemon; usable vs
  missing/prunable vs locked; recent from selected, from open session, from neither; recent
  unusable falls back to open session, then first usable, then none (Next disabled); no repeat under
  project; grouping and group daemon name; session count; filter by project, worktree, branch,
  case, `Default` title, no match, selected-kept-listed; pinned when daemon offline or deleted;
  pinned wins over filter; `moveSelection` skip pinned and unusable, wrap or clamp at ends, empty list.
- `tests/session/NewSessionDialog.test.tsx` (rewritten, 23 references to the radio list move):
  opens on Details with `locationId`, on Picker without; Next, Enter, Change round trip keeping the
  pick; waiting message then Details; start in each kind (terminal, provider, structured with mode,
  prompt sent, blank prompt not sent); refusal keeps form; Start disabled until providers and
  settings answered; Cancel/Change/close disabled while busy; Bypass confirm accepted and declined;
  daemon offline on Details (unavailable, Start disabled) and on Picker (pinned, Next disabled).
- `tests/session/NewSessionPicker.test.tsx` (M2): search, groups, recent, rows, arrows, Enter,
  Enter ignored when pinned, "+ New worktree…" calls `onNewWorktree` and is hidden when the prop is absent, no live daemon message.
- `tests/components/SegmentedChoice.test.tsx`, `SelectField.test.tsx`: selection, arrow keys,
  disabled, menu open/close, Escape through `dialogStack`, hint, RTL-safe.
- `tests/sidebar/Sidebar.test.tsx`, `components.test.tsx`: `location-new-session` present on live
  usable and locked rows and the Default row; absent on stale daemon, offline daemon, missing,
  prunable; press opens the dialog on Details for that row; on a row with both actions, Shift+F10 then Enter lands on New session (it renders before Changes).
- Updated for the extra Next press: `promptPrefill.test.tsx`, `projects.test.tsx`, `issues.test.tsx`,
  `AppShell.test.tsx`, `dialogsEscape.test.tsx`; `tests/i18n` parity already checks `en`/`pl`.

**Playwright mock (fail on today's main)**

- M1 `e2e/new-session-row.spec.ts` (new): "start from a worktree row": expand tree, hover/focus
  `feature-2`, click `location-new-session` named "New session in feature-2", expect the dialog on
  Details naming project-11 / feature-2, press Start, expect `session-header` and a session row under
  `feature-2`. Fails on main: no such control. Also: Details fits 1280x720 (every control and Start
  inside the viewport, dialog `scrollHeight <= clientHeight`), keyboard route (focus row, Shift+F10,
  Enter), no (+) on a row after `pushChange` marks its daemon offline, axe light and dark, phone width.
- M2 `e2e/new-session-picker.spec.ts` (new): "start from the picker": open drawer New session, type a
  branch fragment, ArrowDown, Enter, Next lands on Details of that worktree, Start; fails on main
  (no Next, flat list, no arrow handling). Also: Recent first and preselected, offline daemon's
  worktree hidden, pinned row on `pushChange` remove, "+ New worktree…" opens the new-worktree dialog, from `index.tsx` and from Settings, then lands on Details.
- Existing specs updated in M1 for the Next press (a shared helper `startNewSession(page)` in
  `e2e/helpers.ts`: from the picker, press Next, then Start): `transcript-state`, `background-subagent`
  (uses Start), `drawer`, `pseudo`, `phone`, `worktree-session` (modal drawer pick asserts the
  Recent/preselected row instead of `radio ... ◉`), `shortcuts`, `md3`, `dialogs` (open via the
  drawer; keep the `new-session-dialog` testID; M2 also updates its location search, "No location matches." and checked-listed-first cases, lines 79-93, for the grouped picker), `terminal`. TestIDs kept: `new-session-dialog`,
  `new-session-start`, `new-session-cancel`, `new-session-first-prompt`, `new-session-mode`,
  `new-session-location-search`; new: `new-session-next`, `new-session-change`,
  `new-session-agent`, `new-session-mode-select`, `new-session-new-worktree`, `location-new-session`.

**Kind stack e2e (`e2e/stack`)**: no new case. The change adds no daemon or protocol behaviour and
the session-creation call is byte-identical (spec Assumptions); the mock specs cover the UI. The
four stack specs that drive the dialog (`projects`, `terminal`, `structured`, `structured-default`)
are updated in M1 for the Next step and the agent row (`getByRole("radio", {name:"claude_code"})`
stays valid, the segment is a radio). `stack/projects.spec.ts` asserts the new worktree checked; after
M1 it asserts the Details header names `e2e-wt`.

**Quickstart visual pass (§B)**: screenshots of both steps in light and dark, and the row action
hovered, via `screenshots.spec.ts` entries (chromium only).

## Milestones

| M | Scope | Stories | Deliverable |
|---|---|---|---|
| M1 | Details step, `SegmentedChoice`, `SelectField`, row action in `LocationRow`/`Sidebar`, two-step dialog shell with today's flat list kept as the Picker step (plus Next), `worktreeChoices` live/usable part, catalogs, existing specs updated, docs for the row action and Details, mock spec `new-session-row` | US1, US2 | PR, mergeable alone: the row works and the dialog fits |
| M2 | Redesigned Picker: Recent, groups, `PickerRow`, search, pinning, unusable rows, keyboard, "+ New worktree…" (hosted in `index.tsx` and `settings.tsx`), mock spec `new-session-picker`, screenshots, docs | US3 | PR |

Two milestones: M1 is shippable because the old list in the Picker step still satisfies FR-004; M2
swaps its content only.

## Post-design Constitution re-check

Unchanged: all PASS. The only new dependency is none (Paper `Menu` already used by `OverflowMenu`).
