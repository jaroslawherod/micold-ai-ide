# Implementation Plan: Coordinator Desk

**Branch**: `claude/project-thread-y3jcu8` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: [spec.md](spec.md), design A ([design/](design/)), issue #2989.

## Summary

The web client's main address opens a desk built around one selected coordinator. The change is in
`apps/client` only: the desk reuses the snapshot, the requests, the chat (`SessionContent`), the
board and the dialogs that the coordinator page uses today, and today's Overview moves unchanged to
`/sessions` ("All sessions"). No Rust, protocol, storage or chart change.

## Technical Context

**Language/Version**: TypeScript, React 19, React Native Web (Expo, expo-router, static export).

**Primary Dependencies**: react-native-paper, zustand, `@micold/protocol`. None added.

**Storage**: browser only. `localStorage` (last shown coordinator, tab per coordinator) and
`sessionStorage` (this window's coordinator).

**Testing**: Jest with Testing Library (`apps/client/tests/`), Playwright against the mock
(`apps/client/e2e/`, Chromium, Firefox, WebKit), one browser check against the real stack
(`scripts/e2e/e2e-kind-local.sh`, new row L26).

**Target Platform**: current Chromium, Firefox and Safari; widths from 320 px.

**Project Type**: web client.

**Constraints**: theme tokens only; English and Polish texts; no new server request.

**Scale/Scope**: one new screen, one moved screen, about 12 client files new and 10 changed or removed.

## Constitution Check

| Principle | Before research | After design |
|---|---|---|
| I. Test-First | PASS: each rule and component has a failing test first | PASS: *Test strategy*; real path in row L26 |
| II. Multi-Session | PASS: no session state added; selection is per window | PASS: the centre is keyed by coordinator, so no draft crosses over |
| III. Worktree Integration | PASS: untouched | PASS |
| IV. Kubernetes, user-owned data | PASS: no runtime or server data change | PASS: browser keys hold coordinator ids only |
| V. TypeScript client, Rust core | PASS: generated types only, strings through i18n | PASS |
| VI. Browser reach | PASS: storage behind `platform/storage.ts` | PASS: mock e2e in three engines |
| VII. Documentation | PASS: user guide in the same PR | PASS: FR-024 |
| VIII. Reusable UI | PASS: kit first | PASS: `EmptyState` joins `src/ui/`; `StateMark` is extracted from `StateIndicator` (research R10) |
| IX. Domain layout | PASS | PASS: desk code in `features/coordination/desk/` |

No violations, so Complexity Tracking is empty.

## Design

### Addresses (FR-001, FR-002, FR-013, FR-014)

Full table: [contracts/desk-ui.md](contracts/desk-ui.md). The desk reuses `/coordinator?id=`, so
saved addresses, `openCoordinator` and notification clicks already land on it.

- `features/coordination/desk/address.ts` (new): `deskHref`, `openCoordinator` (moved from
  `CoordinatorsSection.tsx`; the Overview and the notifications use it) and `windowDesk()`, the address
  of the desk on this window's coordinator.
- `app/(app)/index.tsx`: with `session`, `changes`, `runs` or `file` in the query it redirects to
  `/sessions` with the same query; otherwise it renders the desk without an id. Both keep any
  other query parameter.
- `app/(app)/coordinator.tsx`: renders the desk with the id.
- `app/(app)/sessions.tsx` (new): today's `Home` moved unchanged, using
  `useSessionHistory("/sessions")`.
- `useShellDrawer` (used only by `/sessions`) gains a "Coordinators" destination, first in the drawer's
  header and in the rail, opening `windowDesk()`. It is the visible way back of FR-013 on the Overview,
  Changes, Runs and a session (US3 s4), beside the home link; on a phone it is in the modal drawer.
- `settings.tsx` has no drawer and gets none: `openSession` pushes `/sessions?session=`, and `onBack`
  without a history opens `windowDesk()`. With a history it goes back to where it came from, as today.

### Selection (FR-002, FR-003, US1)

`features/coordination/desk/selection.ts` (new) holds the pure `resolveSelection` and the two
remembered ids ([data-model.md](data-model.md)). The desk waits for the first snapshot, then
replaces an address that names no existing coordinator with the resolved one. An id just created
here is exempt until the snapshot lists it. Picking pushes a history entry (replaces the phone
drawer's entry). The centre and the right column are keyed by the coordinator id, which resets
answer drafts and the composer; the open worker is in the address and is dropped (FR-003, concurrency edge case).

### Coordinator list and shell (FR-004, FR-005, FR-012)

The list is the existing `AppShell` navigation drawer, so resize, collapse, the phone's modal drawer,
focus return and RTL come with it.

- `desk/CoordinatorList.tsx` (new, replaces `CoordinatorsSection.tsx`): header "New coordinator";
  body of `AppListRow` rows with the state's `StateMark` (dot and word), unfinished worker count and badge; footer
  "All sessions" with `snapshot.sessions.length` and `triage(...).counts["needs-you"]`, which is the
  Overview's waiting group (US3 s1).
- `src/ui/StateMark.tsx` (new, extracted): the glyph, word, tone and pulse of `StateIndicator`, which
  keeps its props and test ids and becomes the session states' mapping onto it. The desk maps
  `coordinatorStateKey` onto it (`coordinatorMark` in `coordinatorCauseKey.ts`).
- `ShellDrawer` gains `footer`, passed to `NavigationDrawer`'s existing `footer` and pinned at the
  end of `ModalDrawer`.
- Collapsed rail: one destination per coordinator (`RailDestination` gains `badge`), then "All
  sessions"; the rail scrolls when they do not fit.
- `useQuestionNotifications` moves from the sidebar to a `QuestionNotifier` mounted by the desk,
  sessions and Settings screens. The desk also notifies of sessions that need the user and of failed
  setups (`DeskNotifiers.tsx`), as the sidebar does on "All sessions". The sidebar tree no longer lists coordinators.
- The home link goes to the desk on this window's coordinator, and does nothing on the desk.

### Desk layouts (FR-006 to FR-011, FR-018, FR-019)

`desk/Desk.tsx` picks one of three layouts. The pane width is the window less the drawer or rail.

| Layout | When | Content |
|---|---|---|
| phone | window below 600 (`BREAKPOINT`) | header (name, state, badge, overflow), first counted item with "1 of n", workers summary, chat, composer. The menu is the top bar's navigation icon |
| compact | from 600, pane below `DESK_SIDE_MIN_PANE` (800) | list, header with tabs, badge and overflow; the Chat tab holds item card, workers summary, chat |
| full | pane 800 and more | list, header with tabs, centre, right column of `DESK_SIDE_WIDTH` (340): Needs you, Workers, Queue |

The constants are new in `theme/layout.ts`. The pane is never narrower than `DESK_MIN_PANE` (360):
`ShellDrawer` gains `maxWidth`, which the desk sets to the window's width less 360, and `AppShell`
shows and lets drag the drawer up to it. At 600 that is 240, the drawer's least width; from 840 it no
longer limits. The remembered `drawerWidth` is not changed by the cap, so other screens keep it.

**Scrolling.** The page itself never scrolls; the header and the composer stay. The first item of phone
and compact is in `ItemArea`, taken over from `ChatQuestions.tsx`: a `role="region"` named "Needs you",
focusable by keyboard, at most 35 % of the window's height, scrolling inside, with the "1 of n" mark
outside the scrolled part. Its options stay reachable by scrolling that area, and the transcript gives
up height before the composer does. In full, the right column is one such focusable region with its own
scroll (no cap: it is as high as the pane); the chat scrolls inside `SessionContent`. A view of phone
and compact scrolls as a whole under its back control.

In phone and compact, the overflow menu and the badge open a view named in the address
(`view=needs|board|workers|queue`, compact only `needs` and `queue`), so the browser's Back and the
view's back control return to the chat. A view is not remembered; wide tabs are (`useCoordinatorTab`,
now `chat`, `kanban`, `children`; a stored `inbox` reads as Chat).

Components in `features/coordination/desk/`:

- `DeskHeader.tsx`: name, state, project names, tabs, `OverflowMenu` (Start or Start again, Edit
  projects, Remove); the dialogs and refusals move here from `CoordinatorPage.tsx`, which is removed.
- `DeskChat.tsx`: `SessionContent` for a running coordinator, else the state panel (FR-015, US5):
  `EmptyState` with state, cause and Start, or for a failure `AppBanner` with Start again (R-STATE-3); a progress mark while starting or
  recovering; no action when removing or unknown. `ChatQuestions.tsx` is replaced by `ItemArea.tsx`
  (*Scrolling*).
- `NeedsYou.tsx` (replaces `InboxPane.tsx`): the order of FR-009 from `needsYouItems`. No answered
  cards, with one exception: a card this window tried to answer stays, uncounted and behind the
  counted ones, until the request succeeds or the user hides it, so a refusal shows "someone answered
  first" and `answered_by` (US2 s3).
- `QuestionCard.tsx` (changed, moved to the kit's primitives): asker (worker title or
  "coordinator") and time, options as `tonal`, "Answer in your own words" opens the field; the field
  shows directly when there are no options; "Dismiss" when the asker stopped.
- `WorkerList.tsx`: title, state word, short PR chip, needing the user first (`sortChildren`),
  finished folded. The Workers tab stays `ChildrenPane` with all its actions; its "to question"
  action focuses the card in Needs you (opening the view where there is no right column).
- `QueueList.tsx`: `queueOf` numbered, with `Mark` for run first, on hold and blocked.
- Opening a worker pushes `&worker=<unit>` onto the desk's address and shows today's child transcript in
  the centre, with "back to <coordinator>" (US2 s5) and the right column kept in full. The control and the
  browser's Back both return to the tab or view it was opened from; a reload keeps the worker. Picking a
  coordinator drops the parameter; a unit that is not a worker of the selected one is ignored.

Shortcuts and switcher (FR-014): the New session dialog, its no-daemon toast, the quick switcher and
Alt+Up/Down move from `index.tsx` into `features/platform/shell/useSessionActions.tsx`, used by the
desk and sessions screens; on the desk, opening a session pushes `/sessions?session=`. The
`StatusBar` is on both.

### States and texts (FR-015 to FR-017, FR-020, FR-022)

Before the first snapshot: a progress mark, never "no coordinators". A lost connection keeps the last
snapshot under the existing `ConnectionBanner`. No coordinator: `EmptyState` with "New coordinator"
for who may change things. Read only: an info line "read only" and no controls (`useMayChange`).
Removal elsewhere resolves to the first coordinator. New keys are `desk.*` in `en.json` and
`pl.json`; none names a daemon, pod or node. Updates arrive through the existing feed.

### UI rules (FR-021)

From `docs/development/ui-design-rules.md`, as the `ui-design` skill returned them:

- #principles R-PRIN-1..5; #spacing-scale R-SPACE-1..3; #type-scale-and-roles R-TYPE-1, 2, 4.
- #radius-and-elevation R-SHAPE-1, 2, R-ELEV-1, 2: columns divided by `outlineVariant`, no shadows.
- #colour-roles R-COLOR-1..4: state is a word and a dot; `success` running, `error` failed.
- #density R-DENS-1, 2: 40 px targets on a phone. #iconography R-ICON-1, 2.
- #motion R-MOTION-1..3; #light-and-dark R-THEME-1; #empty-loading-and-error-states R-STATE-1..3.
- #components R-BTN-1, 2 (only "Send" is primary; "New coordinator" and option buttons are tonal),
  R-INPUT-1, R-DIALOG-1, R-LIST-1, R-CARD-1, R-MENU-1, R-CHIP-1, R-BANNER-1, R-TOOL-1, R-COMP-1,
  R-TCARD-1 (transcript keeps its column of about 720 px).

Where the mock and the rules differ, the rules win (research R7). The one new pattern, a persistent
right column, is in the approved design; the PR adds a "Coordinator desk" section to the rules page.
The mocks do not draw compact, empty, stopped, loading, read-only, phone views, rail or light theme:
they follow the rules above and are shown as screenshots in the PR.

### Documentation (FR-024)

`docs/user-guide/coordinators.md` and `web-client.md`: the desk, "All sessions", the phone layout,
"Workers" for "Children", "Needs you" at the side.

## Test strategy

| Requirements | Layer |
|---|---|
| FR-002, FR-009 order and counts, FR-011 order, FR-004 worker count | Jest, pure functions (`selection`, `needsYouItems`, `queueOf`) |
| FR-003 to FR-010, FR-015, FR-017, FR-019, read only, refusals | Jest component tests in `tests/features/coordination/`; the tests of `CoordinatorPage`, tabs, inbox and sidebar move to the new components |
| FR-013, FR-014 redirects, ways back, shortcuts | Jest (`tests/app/`, `AppShell`, `useShellDrawer`, `SettingsRoute`), Playwright `desk.spec.ts`, `shortcuts.spec.ts` |
| FR-001, FR-018, FR-022, FR-023, US1 to US6, two windows | Playwright `e2e/desk.spec.ts` (new), wide and phone, three engines |
| FR-016, FR-020, FR-021, SC-002, SC-005, 320 px | catalog parity, `pseudo.spec.ts`, `rtl.spec.ts`, axe and geometry gates in `screenshots.spec.ts` (320, 390, 600 with the remembered drawer at 480, 800, 1024, 1440, light and dark) |
| Long content, SC-001 on a phone | Playwright geometry in `desk.spec.ts`: 390x844 and 600x844 with a long question body and many options; the last option is reached by scrolling the item area, the composer is in the viewport throughout; at 1440x900 the right column scrolls alone |
| Real path (Principle I) | row L26 on the kind local stack, below |
| FR-024 | docs build; [quickstart.md](quickstart.md) §B visual pass |

The Playwright helper `signIn` lands on the desk and then opens "All sessions", so existing specs
keep their steps; desk specs use a new `signInToDesk`.

**Row L26** (part a of `scripts/e2e/e2e-kind-local.sh`, after L17): `scripts/e2e/e2e-desk-browser.mjs`
drives Chromium against the stack's real web client, orchestrator and coordinator pods: open the
link of `local-stack-link.sh --url`, create a coordinator in the UI and see it running with a composer, create a
second, see it selected, reload, still selected; open "All sessions" and go back; remove the first, see the second
running with a composer (the runner's memory holds one coordinator pod at a time), remove it. It
adds the row to `e2e-inventory.txt`, the script to `scripts/ci/ci-e2e-map.txt`, and pnpm install and
`playwright-install.sh` to the `local-a` leg in `ci.yml`. The PR carries the `run-e2e` label.
Answering a question needs a signed-in CLI, which CI has not, so that flow is proven on the mock.

## Delivery

One implementation milestone, one PR (the user asked for fewer, larger PRs): a half-moved main screen
is not shippable. Order inside it: pure logic, desk and `/sessions` routes, centre and right column,
compact and phone, e2e and screenshots, L26, docs. The design documents ship in the design PR first.

## Project Structure

```text
specs/2989-coordinator-desk/   plan.md research.md data-model.md quickstart.md contracts/desk-ui.md
apps/client/app/(app)/         index.tsx coordinator.tsx sessions.tsx (new) settings.tsx
apps/client/src/features/coordination/desk/   new, see Design
apps/client/src/features/platform/shell/      AppShell, useShellDrawer, ModalDrawer, NavigationDrawer, NavigationRail, useSessionActions (new)
apps/client/src/ui/            EmptyState.tsx, StateMark.tsx (new), StateIndicator.tsx
apps/client/src/platform/storage.ts, theme/layout.ts, i18n/en.json, i18n/pl.json
apps/client/tests/, apps/client/e2e/
scripts/e2e/, scripts/ci/ci-e2e-map.txt, .github/workflows/ci.yml
docs/user-guide/, docs/development/ui-design-rules.md
```

**Structure Decision**: web client only, grouped by domain (`coordination`, `platform`).

## Complexity Tracking

None.
