# Implementation Plan: Web client usability improvements

**Branch**: `claude/project-thread-zdmqzt` | **Date**: 2026-12-05 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2174-web-client-usability/spec.md`

## Summary

The web client's layout review (issue #2174, Q1–Q14, B1–B6) plus the user's Material Design 3
rebuild (US11) and the language move to Settings. Almost all work is in `apps/client`: a triage
Overview whose cards open what they show and whose "needs you" agrees with the status bar; dialogs
that close on Escape (one shared `AppDialog`); a New session dialog with sensible defaults; a pinned
composer and a framed terminal; a Changes view that opens on its first file; then an MD3 app shell
(48 px top app bar, navigation drawer that resizes and collapses to a rail, New session FAB, modal
drawer and one-level-at-a-time below 600 px), a Settings page with Appearance (language, theme), and
a keyboard-navigable sidebar tree with worktrees nested under their parent. The one protocol change
carries each worktree's parent to the client: the daemon adds the live parent's directory to
`WorktreeSnapshot`, the orchestrator turns it into `Location.parent_id` (protocol 102 → 103,
optional both ways). Four milestones, quick wins first; the Rust change ships before the tree that
needs it. Mechanisms and rejected alternatives: [research.md](research.md).

## Technical Context

**Language/Version**: TypeScript ~5.9 with React 19, React Native 0.88 / React Native Web 0.21,
Expo 58 and expo-router for `apps/client` and `packages/protocol`; Rust (workspace toolchain,
`rust-toolchain.toml`) for `micold-core` and `micold-daemon` (daemon and orchestrator) in M2 only.

**Primary Dependencies**: existing: react-native-paper ^5.15.5 (MD3 components: `Appbar`, `FAB`,
`IconButton`, `Tooltip`, `Menu`, `Chip`, `Searchbar`, `Dialog`, `Portal`), zustand ^5.1, expo-font,
`@formatjs/intl`, serde/schemars (`scripts/api-types.sh`). **New**: `@expo/vector-icons` 15.1.1
(MIT; latest on npm checked 2026-12-05; Paper's own MaterialCommunityIcons set, fonts bundled through
`src/platform/fonts.ts`, R2). No new crate.

**Storage**: browser `localStorage` only, per browser: `micold.locale` (existing), `micold.theme`,
`micold.drawer.width`, `micold.drawer.collapsed` ([data-model.md](data-model.md)). Nothing new on the
daemon or orchestrator; the parent link the daemon already persists (specs 1857, 1945) is read, not
written.

**Testing**: client jest + Testing Library (`apps/client/tests/`), Playwright mock e2e
(`apps/client/e2e/`, Chromium, Firefox, WebKit) with `@axe-core/playwright`, geometry gates in
`e2e/screenshots.spec.ts` (Chromium); Rust `cargo test -p micold-core` and
`-p micold-daemon --test orchestrator` (M2); `scripts/api-types.sh --check`; `mise run gate` before
each push (cloud: `scripts/gate.sh`, `pnpm --filter @micold/client typecheck|lint|test`). Layer per
requirement: *Test strategy* below.

**Target Platform**: web client in current Chromium, Firefox and Safari, 390 px phones to desktop;
Linux daemons and orchestrator.

**Project Type**: web client (React Native Web) plus one field through the Rust daemon and
orchestrator.

**Performance Goals**: tree build and filter under one frame (16 ms) for 500 rows (pure functions over
the snapshot, memoised per snapshot like `sidebarTree`); no layout shift when a session changes group
(cards keep fixed-height lines, as `OverviewCard` does today).

**Constraints**: every string in en + pl (FR-034); start/end layout only, no left/right (existing lint,
`src/theme/layout.ts`); colours only from the theme (FR-041, new lint rule); 48 px touch targets; the
`BREAKPOINT` stays 600 px (A5); top app bar 48 px (A8); geometry of FR-042.

**Scale/Scope**: about 14 new shared components, 1 new route, 3 new preference keys, 2 new URL
parameters, 1 wire field per hop; roughly 4,000 changed lines across four milestones.

## Constitution Check

*Re-checked after Phase 1 design: unchanged.*

| Principle | Status |
|---|---|
| I Test-first | PASS. Every task is preceded by its failing test (the tasks unit orders them, TDD extension): pure models (needs-you, triage, tree, filter, preferences, shortcuts, dialog stack) in jest first; components with Testing Library; browser behaviour (Escape, keys, persistence, geometry) in Playwright; the wire field in core and socket tests. |
| II Multi-session | PASS. No new per-session state. Needs-you excludes only the session open in this window; tree expansion and drawer state are per window; preferences are per browser and hold no session data. Sessions moving group keep focus on the same row key. |
| III Worktree integration | PASS. Worktrees nest under their recorded parent with the project root (`default`) as the root, the sanctioned Default location (#1945). The parent link is the daemon's existing record; no git step is asked of the user. The socket test covers a parent's removal (Isolation & lifecycle gate). |
| IV Local-first storage | PASS. Preferences stay in the browser; the icon font is bundled, not fetched; the parent link travels the existing daemon → orchestrator → client path with no new service. |
| V TS + RN client, Rust core | PASS. Client types for `parent_id` are generated from the Rust schema; `Option` on both hops makes "no parent" explicit; client unions (`TriageGroup`, `TreeRow`, theme choice) make invalid states unrepresentable. |
| VI Linux daemons, web reach | PASS. Escape, `?` (typed character), Alt+N (`code`), Ctrl/Cmd, pointer drag and storage fallbacks sit behind `src/platform/` helpers and the shortcut registry; mock e2e runs in all three browsers. |
| VII Documentation | PASS. Each milestone's PR updates `docs/user-guide/web-client.md` for what it ships (FR-037); M2 adds the field to `docs/development/api-types.md` only if that page lists fields (it documents the regeneration, which is unchanged). |
| VIII Reusable UI | PASS. Every new interactive element is a shared typed-props component in `src/components/` ([contracts/client-ui.md](contracts/client-ui.md)), built on Paper where Paper has it; existing per-dialog Escape handlers are replaced by the shared one. |

No violations; Complexity Tracking lists only the one added dependency for the record.

## Requirement map

| Requirement | Milestone | Where |
|---|---|---|
| FR-001 | M1 | `components/OverviewCard.tsx` pressable card + session lines; `features/overview/Overview.tsx` |
| FR-002 | M1 | `features/attention/attention.ts` `needsYou` (BUG-3075: one rule for workers and stopped sessions, also for notifications and row marks); `navigation/StatusBar.tsx`; `attention/AttentionList.tsx`; data-model *Needs-you set* |
| FR-003 | M1 | `StatusBar.tsx` "Need you: N" button → first needs-you session at press time |
| FR-004 | M1 | `features/overview/triage.ts` (new), `Overview.tsx` counts + groups; data-model *Triage group* |
| FR-005 | M3 | `features/shell/AppShell.tsx` (new) levels below 600 px; `components/ModalDrawer.tsx`; `navigation/history.ts` `?changes=`; R5 |
| FR-006 | M3 | session header in `features/session/SessionContent.tsx`: `IconAction` back arrow + breadcrumb |
| FR-007 | M3 | `components/TopAppBar.tsx`, account `OverflowMenu` with Sign out (`AuthService.signOut`) |
| FR-008 | M3 | `app/sign-in.tsx` centred card ≤ 400 px, `LocalePicker` removed |
| FR-009 | M1 | `components/AppDialog.tsx` + `platform/dialogStack.ts`; all dialogs migrate; R4 |
| FR-010 | M1 | `session/NewSessionDialog.tsx`: preselect selected/open worktree; kind from `getSettings(daemon).defaultProvider` |
| FR-011 | M1 | `NewSessionDialog.tsx` location search (Paper `Searchbar`), filter on project, worktree, branch |
| FR-012 | M1 | `NewSessionDialog.tsx` Start `mode="contained"`, others text/outlined |
| FR-013 | M3 | `app/(app)/settings.tsx` (new), `features/settings/SettingsPage.tsx` (new) sections; `SettingsDialog.tsx` deleted; Daemons gets the `worktreeGuard`, `notifications`, `saveTerminalHistory` switches, Integrations the `pullRequests` (+ `settings-pr-off` hint), `githubIssues`, `jira` switches; jest: every `SWITCHES` key renders on the page; R6 |
| FR-014 | M3 | `components/LocalePicker.tsx` only in Settings › Appearance; removed from `index.tsx` header and `sign-in.tsx` |
| FR-015 | M3 | `LocalePicker` endonym table, not translated; test under pseudo locale |
| FR-016 | M3 | `platform/preferences.ts` (new) theme; `app/_layout.tsx` resolves scheme; R7 |
| FR-017 | M3 | `components/RelativeTime.tsx`; `settings/DaemonConnections.tsx` and token lists |
| FR-018 | M4 | `features/sidebar/tree.ts` (new), `components/TreeView.tsx`, `Sidebar.tsx`; R8 |
| FR-019 | M4 | `TreeView` roving focus + key map |
| FR-020 | M4 | `tree.ts` `visibleRows(filter)`; drawer filter box |
| FR-021 | M3 (FAB, Overview destination, Add project at end) / M4 (filter, tree) | `components/NavigationDrawer.tsx` header/body/footer |
| FR-022 | M2 (wire) / M4 (nesting) | [contracts/location-parent.md](contracts/location-parent.md); `tree.ts` fallback rule |
| FR-023 | M4 | project row: `IconAction` New worktree, `OverflowMenu` Setup/Forget, wrapping name |
| FR-024 | M4 | `components/LocationRow.tsx` Changes badge (`IconAction`), "Changes" line removed |
| FR-025 | M3 | `NavigationDrawer` on `surfaceContainerLow`, divider; icons on actions |
| FR-026 | M4 | `components/ResizeHandle.tsx`, `components/NavigationRail.tsx`, `preferences.ts` width/collapsed; R9 |
| FR-027 | M1 | `transcript/TranscriptView.tsx` + `Composer.tsx` layout: transcript scrolls, composer fixed |
| FR-028 | M1 | `components/ChoiceChip.tsx` replacing `EffortPicker` beside Send; hint string (Cmd on macOS via `platform/`) |
| FR-029 | M1 | `terminal/TerminalView.web.tsx` framed surface + placeholder states; Paste (today inside `TerminalView.web.tsx`) moved into the session header row (`session/SessionContent.tsx`) |
| FR-030 | M1 (first file, side by side) / M3 (phone file level) | `changes/useChanges.ts` initial selection; `ChangesView.tsx` row layout from 600 px; `?changes=&file=` |
| FR-031 | M4 | `components/ShortcutSheet.tsx` over `navigation/shortcuts.ts` (new); R10 |
| FR-032 | M4 (M4b) | `IconAction` `shortcut` prop (Go to keeps its "Ctrl+K" label from M3) |
| FR-033 | M4 | `shortcuts.ts` Alt+N matcher; FAB tooltip |
| FR-034 | all | `i18n/en.json`, `i18n/pl.json`; catalog parity test |
| FR-035 | all | `eslint-plugin-react-native-a11y` (existing), Testing Library roles/names, axe in e2e |
| FR-036 | all | [contracts/client-ui.md](contracts/client-ui.md) components in `src/components/` |
| FR-037 | all | `docs/user-guide/web-client.md` per milestone |
| FR-038 | M3 | `components/NewSessionFab.tsx` (extended in drawer, floating on phone list); icon variant in M4 rail |
| FR-039 | M3 (session, Changes, Overview, Settings headers, cards) / M4 (project rows) | `IconAction` + `OverflowMenu` |
| FR-040 | M1 (New session dialog) / M3 (every view) | Paper button modes; e2e count check (SC-012) |
| FR-041 | M3 | `TopAppBar` `scrolled`; tones in `NavigationDrawer`, content pane, `OverviewCard`; ESLint colour-literal rule |
| FR-042 | M3 (drawer 300 px, chrome) / M4 (rail) | geometry gates in `e2e/screenshots.spec.ts`; R9 arithmetic |
| FR-043 | M3 | DOM order in `AppShell`; `ModalDrawer` focus trap; focus ring from `platform/focusRing.ts` |
| SC-001 | M1 | jest over the mock fixture: count == needs-you group size for every state mix |
| SC-002, SC-007, SC-011 | M3, M4 | geometry gates |
| SC-003 | M4 | Playwright: one Tab enters, one more leaves the tree |
| SC-004, SC-008 | M1, M3/M4 | Playwright in three browsers |
| SC-005, SC-006 | M1 | Testing Library + Playwright |
| SC-009 | all | catalog parity test + pseudo-locale e2e (`e2e/pseudo.spec.ts`) |
| SC-010 | M4 | sheet renders the registry; test that every registered matcher has a sheet row |
| SC-012 | M3 | Playwright counts `contained` buttons per view and text buttons per header/card |
| SC-013 | M3 | axe `color-contrast` in light and dark; tone distinctness asserted on computed backgrounds |
| SC-014 | M3 | ESLint rule; theme-switch e2e compares computed colours |

## Test strategy

| Layer | Covers |
|---|---|
| Rust core unit (`micold-core`) | `ParentView::live_dir` and `ParentView::wire`; protocol roundtrip with and without `parent_dir`; schema hash; client API schema |
| Rust daemon (`micold-daemon`) | catalog-only snapshot (before discovery) carries `parent_dir` (unit test in `catalog.rs`); `add_project` fills `parent_id` per contract table; socket test in `tests/orchestrator/ws_projects.rs` for create-from-worktree and parent removal |
| Protocol package jest | `wire.ts` maps `parent_id` → `parentId`; mock fixture parents |
| Client jest (models) | needs-you, triage, tree build/nesting/fallback/cycle, filter + expansion restore, preferences (validation, throwing storage), shortcut matchers (Alt+N vs AltGr, `?`), overlay stack (topmost, busy; a menu over a dialog closes alone; Alt+N and `?` ignored while a drawer or menu is open) |
| Client jest (components) | each shared component's props contract and roles; Overview, New session, Settings sections, composer, terminal placeholder, Changes selection |
| Mock e2e, three browsers | Escape per dialog, keyboard paths, Alt+N, `?`, persistence across reload, phone levels and Back, modal drawer focus, RTL |
| Geometry gates (Chromium) | FR-007, FR-042, SC-002, SC-011 |
| axe (Playwright) | FR-035, FR-043 focus/names, SC-013 contrast |
| Lint | colour literals (SC-014), physical layout (RTL), i18n literal strings, a11y |
| Quickstart §B visual pass | MD3 look, tones, menus at screen edges, long names, touch tooltip |

## Project Structure

### Documentation (this feature)

```text
specs/2174-web-client-usability/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/location-parent.md  contracts/client-ui.md
└── tasks.md   # tasks unit
```

### Source Code

```text
crates/micold-core/src/worktree_parent.rs           # M2: + ParentView::live_dir, ParentView::wire
crates/micold-core/src/protocol/messages.rs         # M2: + WorktreeSnapshot.parent_dir
crates/micold-core/src/protocol/version.rs          # M2: 102 -> 103
crates/micold-core/src/client_api/messages.rs       # M2: + Location.parent_id
crates/micold-daemon/src/state.rs                   # M2: fill parent_dir (discovery overlay) via ParentView::wire
crates/micold-daemon/src/catalog.rs                 # M2: fill parent_dir (catalog-only snapshot) via ParentView::wire
crates/micold-core/src/ssh/remote_path.rs           # M2: literal gains parent_dir: None
crates/micold-daemon/src/orchestrator/directory.rs  # M2: add_project fills parent_id
crates/micold-daemon/tests/orchestrator/ws_projects.rs
packages/protocol/schema/, src/generated/           # M2: scripts/api-types.sh
packages/protocol/src/{types,wire}.ts, mock/fixture.ts
apps/client/app/_layout.tsx                         # M3: theme preference
apps/client/app/(app)/index.tsx                     # M1 Overview/Changes wiring; M3 -> AppShell
apps/client/app/(app)/settings.tsx                  # M3: new route
apps/client/app/sign-in.tsx                         # M3: card, no picker
apps/client/src/components/                         # AppDialog, ChoiceChip (M1); IconAction, OverflowMenu,
                                                    # TopAppBar, NewSessionFab, NavigationDrawer, ModalDrawer,
                                                    # RelativeTime (M3); TreeView, ResizeHandle, NavigationRail,
                                                    # ShortcutSheet (M4); OverviewCard, LocationRow, LocalePicker
apps/client/src/platform/{dialogStack,storage,preferences,keyboard}.ts
apps/client/src/features/overview/{Overview.tsx,triage.ts}
apps/client/src/features/attention/attention.ts
apps/client/src/features/navigation/{StatusBar.tsx,history.ts,shortcuts.ts,keys.ts,QuickSwitcher.tsx}
apps/client/src/features/session/{NewSessionDialog,SessionContent,TerminalPanes,...Dialog}.tsx
apps/client/src/features/transcript/{Composer,TranscriptView,EffortPicker}.tsx
apps/client/src/features/terminal/TerminalView.web.tsx
apps/client/src/features/changes/{ChangesView.tsx,useChanges.ts}
apps/client/src/features/settings/{SettingsPage.tsx,...}   # SettingsDialog.tsx removed
apps/client/src/features/shell/AppShell.tsx
apps/client/src/features/sidebar/{Sidebar.tsx,tree.ts}
apps/client/src/i18n/{en,pl}.json ; apps/client/eslint.config.js ; apps/client/package.json
apps/client/tests/... ; apps/client/e2e/...
docs/user-guide/web-client.md
```

**Structure Decision**: extend the existing client in place: shared primitives in
`src/components/`, the shell as a new feature folder, the sidebar's tree as a pure model beside the
existing `store.ts`; the Rust change follows the 1857 parent-label path one field further.

## Milestones

Four milestones (the project's preference is 3–4 per epic), quick wins first; each ships alone,
with its docs, in priority order of the stories it completes.

| ID | Stories / requirements | Deliverable | Est. lines |
|---|---|---|---|
| M1 | US1, US3, US9 (wide), US8 except FR-006; FR-001–004, 009–012, 027–029, 030 (first file, side by side), 040 (dialog) | Quick wins in today's layout: triage Overview with pressable cards and one needs-you rule, `AppDialog` with Escape on every dialog, New session defaults/search/filled Start, pinned composer with effort chip and hint, framed terminal with placeholder and Paste in its header, Changes opening on its first file. No new dependency. | ~1,000 |
| M2 | FR-022 (wire) | Rust: `ParentView::live_dir`/`wire`, `WorktreeSnapshot.parent_dir` filled in `state.rs` and `catalog.rs`, protocol 103, `Location.parent_id`, orchestrator fill, regenerated api-types, protocol package mapping and mock parents, socket test. | ~400 |
| M3 | US2, US4, US5, US11 (shell); FR-005–008, 013–017, 021 (FAB, Overview, Add project), 025, 030 (phone), 038, 039, 040, 041, 042 (drawer), 043 | MD3 shell and Settings: `@expo/vector-icons`, `IconAction`, `OverflowMenu`, `TopAppBar` with account menu and Sign out, fixed-width `NavigationDrawer` holding the extended FAB and today's sidebar, phone levels with `ModalDrawer` and floating FAB, session back arrow and breadcrumb, Settings page with sections, Appearance language and theme, `RelativeTime`, sign-in card, colour-literal lint, geometry and axe gates. | ~1,600 |
| M4 | US6, US7, US10, rest of US11; FR-018–024, 026, 031–033, 042 (rail) | Sidebar tree and drawer controls: `tree.ts` with parent nesting and filter, `TreeView`, project-row icon button and overflow, Changes badge, `ResizeHandle`, `NavigationRail` with collapse and persistence, shortcut registry, `ShortcutSheet`, Alt+N, shortcut tooltips. | ~1,300 |

Order: M2 does not depend on M1 and may run beside it; M4 needs M2 (parent ids) and M3 (drawer,
`IconAction`, preferences). Task-size gate: the tasks unit sizes every task to under a day; should
M3's or M4's tasks not fit one session, it splits that milestone into two PRs at the line drawn here
(M3a shell, top app bar, Settings and theme / M3b phone levels, modal drawer, FAB and MD3 sweep;
M4a tree, filter and rows / M4b resize, rail, shortcuts) and records the split in the ledger.
**Applied by the tasks unit** (ledger D15): M1 (31 tasks), M3 (50) and M4 (23) did not fit one
session, so tasks.md ships seven PRs: M1a (Overview, dialogs) / M1b (composer, terminal, Changes),
M2, M3a / M3b and M4a / M4b as above. "M1", "M3" and "M4" in this plan cover both halves.

## Complexity Tracking

| Item | Why needed | Simpler alternative rejected because |
|---|---|---|
| New npm dependency `@expo/vector-icons` 15.1.1 (MIT, Expo-maintained) | MD3 icon buttons, FAB, rail and badges need Paper's icon set, which today renders a placeholder because no icon package is installed (R2) | Unicode glyphs cannot render MD3 icons; `@mdi/js` would add `react-native-svg` and a custom Paper icon renderer |
