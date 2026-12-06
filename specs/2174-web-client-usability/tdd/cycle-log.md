# TDD cycle log — 2174 web-client-usability

No `tdd/test-list.md` exists for this feature and `.specify/memory/tdd-profile.md` covers only the Rust
stack, so the `speckit.tdd.run` hook could not run as written. The milestone units follow tasks.md's
own test-first order instead (each test task before its implementation task) and record the red here.
Red and green commands run from `apps/client`.

## M1a

### C1 — overlay stack and AppDialog (T001–T004)
- Tests: `tests/platform/dialogStack.test.ts` (7), `tests/components/AppDialog.test.tsx` (4)
- Red: `pnpm test --testPathPatterns "dialogStack|AppDialog"` against stubs (no-op `push`, `AppDialog` rendering null):
  `Expected number of calls: 1 / Received number of calls: 0` … `Tests: 8 failed, 3 passed, 11 total`
- Green: `src/platform/dialogStack.ts`, `src/components/AppDialog.tsx`; `Tests: 11 passed, 11 total`
- Notes: the native test renderer has no `window` events, so component tests press Escape through
  `handleKeyDown` (`tests/support/escape.ts`); a sync `act` there stalled later rerenders, so it is async.

### C2 — one needs-you rule and the triage board (T005, T006, T010, T011)
- Tests: `tests/attention/needsYou.test.ts` (9), `tests/overview/triage.test.ts` (9)
- Red: `pnpm test --testPathPatterns "needsYou|triage"` against stubs (`needsYou` false, empty board):
  `Expected: true / Received: false` … `Tests: 15 failed, 3 passed, 18 total`
- Green: `needsYou` in `src/features/attention/attention.ts` (`attentionSessions` on it),
  `src/features/overview/triage.ts`; `Tests: 18 passed, 18 total`
- Notes: FR-002 widens the attention list to waiting sessions, so two existing tests in
  `tests/attention/attention.test.tsx` changed their fixture (a working session in the pure test;
  waiting sessions idled in the sidebar mock) to keep testing the daemon-flag path. No assertion loosened.

### C3 — pressable triage Overview and the Need-you jump (T007–T009, T012–T014)
- Tests: `tests/overview/Overview.test.tsx` (8), `tests/navigation/statusBar.test.tsx` (5), `e2e/overview.spec.ts` (3)
- Red: `pnpm test --testPathPatterns "overview/Overview.test|statusBar"` on the old Overview and StatusBar:
  `Unable to find an element with testID: triage-counts` / `need-you-jump` … `Tests: 12 failed, 12 total`
- Green: `OverviewCard` (card button behind the content, pressable fixed-height lines), `Overview`
  (counts, groups and cards as keyed siblings of one grid), `StatusBar` `need-you-jump`, wiring in
  `app/(app)/index.tsx`, strings en + pl; `Tests: 13 passed, 13 total`; whole client suite green.
- Notes: two expectations of the new Overview test were wrong about the fixture (every mock card
  holds a waiting, error or working session, so no idle group); corrected before green, and a separate
  case now builds an idle card. `tests/sidebar/latency.test.tsx` scoped to the tree rows, since the
  attention list above them now lists waiting sessions (FR-002). The e2e spec was written after the
  components (test-after) and ran green in Chromium (Chrome for Testing 158); Firefox and WebKit
  browsers cannot be downloaded in this container.

### C4 — Escape on every dialog (T015, T018, T019)
- Tests: `tests/session/dialogsEscape.test.tsx` (17: Escape closes each of 10 dialogs and the Side by
  side dialog; 6 busy dialogs stay open)
- Red: `pnpm test --testPathPatterns "dialogsEscape"` before the migration:
  `Expected: true / Received: false` (Escape not taken) … `Tests: 11 failed, 6 passed, 17 total`
  (the 6 busy cases passed on red, as Escape did nothing at all; they guard the busy path after it.)
- Green: the 11 dialogs render through `AppDialog` with `busy`; the field-level Escape handlers in
  `QuickSwitcher.tsx` and `LargeEditor.tsx` removed; `Tests: 929 passed, 929 total` (whole client).
- Notes: three existing tests asserted the replaced behaviour and changed with it: the switcher and
  large-editor tests press Escape through the overlay stack instead of the field, and `home.test.tsx`
  reads "Need you" from `need-you-jump`, counting waiting sessions too (FR-002; it asserted the old
  attention-only count, the bug the issue reports).

### C5 — New session defaults, search and filled Start; dialog e2e; user guide (T016, T017, T020, T021)
- Tests: `tests/session/NewSessionDialog.test.tsx` (9 new), `e2e/dialogs.spec.ts` (9), a pseudo-locale
  case in `e2e/pseudo.spec.ts`, and one `dialogStack` listener case
- Red: `pnpm test --testPathPatterns "session/NewSessionDialog"` on the old dialog:
  `Tests: 4 failed, 11 passed, 15 total` (open session's worktree, default kind, search, filled Start;
  "Terminal with no default", "a late default keeps the user's pick" and the selected-worktree cases
  passed on red, as today's dialog already did that)
- Green: `NewSessionDialog` (open session's worktree, `getSettings(daemon).defaultProvider` unless the
  user picked, Paper `Searchbar`, Start `contained`), `Sidebar` passes the selected worktree and the
  open session; `Tests: 938 passed` (whole client); Chromium e2e `55 passed`.
- The dialogs e2e found that react-native-web's TextInput stops a key from bubbling, so Escape in a
  dialog's field never reached the window listener: the listener now runs in the capture phase. Its
  jest case (a field that stops propagation) failed with the bubbling listener (`1 failed, 7 passed`)
  and passes with the capture one. The e2e also found an axe `aria-required-children` violation in the
  attention list, now shown on load because it lists waiting sessions: its header and button moved
  out of the `list` element.
- Notes: two `promptPrefill` tests and one pseudo-locale test assumed Terminal was preselected; they
  pick Terminal explicitly now (FR-010). The SC-005 e2e cannot read the kind radio's state on the web
  (`Choice` renders no `aria-checked`, a pre-existing gap, not fixed here), so it asserts the started
  session's kind instead. `tests/sidebar/latency.test.tsx` (100 ms bound) failed once under a full
  parallel run and passed on three isolated and two full reruns.

### C6 — review round 1 fixes (T016, T013, T008)

- Red: `pnpm test -- tests/session/NewSessionDialog tests/platform/dialogStack` with the new tests on
  the round-1 sources: 7 failed, 19 passed (offline selected worktree fell to "not reachable"; a
  search-hidden location was still Start's target; Start enabled before the default kind arrived;
  an IME-composing Escape closed the dialog).
- Green: the selected worktree is a preference among online locations (`preferredLocationId`); the
  checked row stays listed first under a search; Start waits for providers and settings; the stack
  ignores `isComposing`. The attention list reads the board's needs-you set; the counts row waits
  for the first snapshot. 27 suites, 206 tests pass.

## M1b

### C1 — keyboard platform and ChoiceChip (T022, T023, T027, T028)
- Tests: `tests/platform/keyboard.test.ts` (4), `tests/components/ChoiceChip.test.tsx` (4)
- Red: `pnpm test --testPathPatterns "ChoiceChip|platform/keyboard"` against stubs (`isMac` false,
  `ChoiceChip` rendering null): `Expected: true / Received: false` … `Unable to find an element with
  testID: chip` … `Tests: 6 failed, 2 passed, 8 total`
- Green: `src/platform/keyboard.ts`, `src/components/ChoiceChip.tsx`; `Tests: 8 passed, 8 total`
- Notes: with Paper's `Menu` kept mounted, its first open in a fresh process rendered no items (its
  mount-time hide animation finished after the open and unrendered the portal); the menu is now
  mounted only while open, and the chip takes focus back on close.

### C2 — pinned composer, effort chip, send hint (T024, T029)
- Tests: `tests/transcript/composerLayout.test.tsx` (6)
- Red: `pnpm test --testPathPatterns composerLayout` on the old transcript: `Unable to find an element
  with testID: transcript-scroll` … `composer-actions` … `effort-chip` … `composer-hint` …
  `Tests: 6 failed, 6 total`
- Green: `TranscriptView` (own `ScrollView`, composer below it), `Composer` (effort chip beside Send,
  hint), `EffortPicker.tsx` deleted; `pnpm test --testPathPatterns "transcript/|composerLayout|SessionContent"`:
  `Tests: 84 passed, 84 total`

### C3 — framed terminal, placeholder, Paste in the header (T025, T030)
- Tests: `tests/terminal/placeholder.test.tsx` (6), `tests/session/sessionHeader.test.tsx` (3)
- Red: `pnpm test --testPathPatterns "terminal/placeholder|sessionHeader|session/TerminalView.test"`
  against a stub `paste.tsx`: `Unable to find an element with testID: terminal-frame` … `received value
  must be a host instance` (no placeholder) … `Unable to find an element with testID: session-header` …
  `Tests: 8 failed, 23 passed, 31 total` ("goes away with the first output" passed on red: there was
  no placeholder to remove)
- Green: `TerminalView.web.tsx` frame and placeholder states, `paste.tsx`, `SessionContent` header;
  `Tests: 111 passed, 111 total`

### C4 — Changes opens on its first file, side by side from 600 px (T031, T033)
- Tests: `tests/changes/initialSelection.test.tsx` (4)
- Red: `pnpm test --testPathPatterns initialSelection`: `"selected": false` (expected true) …
  `Unable to find an element with testID: changes-body` … `Tests: 3 failed, 1 passed, 4 total`
- Green: `useChanges` selects the first file of a location's or source's first list; `ChangesView`
  row layout from `BREAKPOINT`; 10 existing Changes tests followed FR-030 (drift-M1b.md);
  `pnpm test`: `Tests: 969 passed, 969 total`. Chromium e2e: `60 passed` (composer, terminal,
  changes and pseudo specs included).

## M2

### C1 — `ParentView::live_dir` and `wire` (T035, T041)
- Tests: `worktree_parent::tests::worktree_parent_live_dir_is_only_a_known_worktree`,
  `worktree_parent_wire_is_the_label_and_the_live_dir`
- Red: `cargo test -p micold-core --lib worktree_parent --no-run`: `error[E0599]: no method named
  `live_dir` found for struct `worktree_parent::ParentView`` (and `wire`)
- Green: `ParentView::live_dir`, `ParentView::wire`; `cargo test -p micold-core --lib worktree_parent`:
  `18 passed`

### C2 — `WorktreeSnapshot.parent_dir`, protocol 103, `Location.parent_id` in the schema (T036, T042, T045)
- Tests: `protocol_roundtrip::a_worktree_snapshot_carries_its_live_parent_dir_only_when_it_has_one`,
  `client_api_schema::a_location_has_an_optional_parent_id`, the two version pins
- Red: `error[E0560]: struct `WorktreeSnapshot` has no field named `parent_dir``
- First green attempt with `skip_serializing_if` failed two existing postcard round-trips
  (`postcard decode` at protocol_roundtrip.rs:99); switched to `#[serde(default)]` (drift-M2.md).
- Green: `cargo test -p micold-core --test main -- protocol_roundtrip schema_hash client_api_schema
  client_api_vectors`: `86 passed`; `scripts/api-types.sh --check`: exit 0

### C3 — both snapshot builders and `add_project` (T037, T038, T039, T043, T044)
- Tests: `catalog::parent_dir_tests::a_catalog_only_worktree_carries_its_live_parent_dir`,
  `orchestrator::directory::tests::add_project_sets_parent_id_only_to_a_listed_live_parent`,
  `ws_projects::a_worktree_carries_its_parent_id_until_the_parent_is_removed`
- Red: written against the old types; the crate did not compile (`no field `parent_dir``,
  `no field `parent_id` on type `Location``)
- Green: `cargo test -p micold-daemon --lib -- parent_dir_tests add_project_sets_parent_id`: `2 passed`;
  `cargo test -p micold-daemon --test orchestrator ws_projects`: `7 passed`

### C4 — protocol package (T040, T045)
- Tests: `packages/protocol/tests/wire.test.ts` (4), `mockContract.test.ts` (fixture parent cases)
- Red: `pnpm --filter @micold/protocol test`: `Expected: "d1:p1#feature-auth" Received: undefined` …
  `Expected: > 0 Received: 0` … `Tests: 3 failed, 7 passed, 10 total`
- Green: `types.ts` `parentId`, `wire.ts` mapping, fixture `parentOf`; `Tests: 209 passed, 209 total`;
  `typecheck` 0; client `pnpm test`: `Tests: 982 passed, 982 total`, client typecheck 0


## M3a

### C1 — guarded storage and browser preferences (T047, T054)
- Tests: `tests/platform/storage.test.ts` (3), `tests/platform/preferences.test.ts` (19)
- Red: `Cannot find module '../../src/platform/preferences'`, `Cannot find module '../../src/platform/storage'`
- Green: `src/platform/storage.ts`, `src/platform/preferences.ts`, `localeStore.ts` re-pointed; the
  existing `tests/i18n/localeStore.test.ts` stays green

### C2 — the icon font (T048, T053)
- Test: `tests/theme/fonts.test.ts` "bundles the MaterialCommunityIcons font …"
- Red: `expect(received).toHaveProperty(path) Expected path: "MaterialCommunityIcons"` (then keyed by
  the family `material-community` the icon set renders with)
- Green: `@expo/vector-icons` 15.1.1, its `.ttf` in `fontAssets`

### C3 — IconAction, OverflowMenu, TopAppBar, RelativeTime (T049–T051, T055–T057)
- Tests: `tests/components/{IconAction,OverflowMenu,TopAppBar,RelativeTime}.test.tsx` (20)
- Red: `Cannot find module '../../src/components/IconAction'` (and the other three)
- First green attempts failed: Paper's IconButton overrides `accessibilityState` (disabled lost),
  Paper's Appbar.Header puts the testID on an inner surface at 64 px, a translator inside an
  IconAction broke a menu rendered in a dialog's portal. Fixed: disabled IconAction wraps a
  hoverable Pressable, TopAppBar is a plain row, IconAction takes no translator.
- Green: `Tests: 20 passed`

### C4 — colour-literal lint (T052, T058, T059)
- Test: `tests/lint/colourLiterals.test.ts` (9, ESLint CLI in a child process)
- Red: `Tests: 6 failed, 3 passed` (every literal case unreported; the allow and physical-layout cases pass)
- Green: four selectors appended to the one `no-restricted-syntax` entry, a `src/theme/**` block with
  physical layout only; `pnpm lint` clean with no source change (no colour literal outside the theme)

### C5 — app shell and sign-in card (T060–T063)
- Tests: `tests/shell/AppShell.test.tsx` (8), `tests/app/signIn.test.tsx` (+2)
- Red: `Tests: 9 failed, 10 passed` (no `top-app-bar`, a radiogroup on both pages, no `sign-in-card`)
- Green: `src/features/shell/AppShell.tsx`, `signOut.ts`, home screen inside it, sign-in as a card

### C6 — Settings page, Appearance, last seen (T064–T066, T068–T071)
- Tests: `tests/settings/SettingsPage.test.tsx` (10), `tests/settings/lastSeen.test.tsx` (2),
  `tests/components/LocalePicker.test.tsx` (+2), `tests/app/layout.test.tsx` (+5)
- Red: `Cannot find module '../../src/features/settings/SettingsPage'`; `LANGUAGE_NAMES` undefined;
  the root layout ignored the theme preference (5 failed)
- Green: client `pnpm test`: `Tests: 1063 passed, 1063 total`; lint 0; typecheck 0

### C7 — e2e (T061, T067, T072)
- Specs: `e2e/topbar.spec.ts` (7), `e2e/settings.spec.ts` (6), the 48 px gate in
  `e2e/screenshots.spec.ts`, Settings and top-bar cases in `e2e/pseudo.spec.ts`; every spec that used
  the home page's language picker or the settings dialog moved to Settings
- Red (first run): the account menu did not give the keyboard back to its button (Paper's IconButton
  ref is its container); axe `role-img-alt` on Paper's icons and `aria-allowed-attr` on the section list
- Green: Chromium `76 passed` (`PW_CHROMIUM_CHANNEL=chrome`, mock export)

### C8 — Review A r1 fixes (F1 test-first; F2, F3 MINOR without a test)
- Test: `tests/settings/daemonSettingsProvider.test.tsx` (2): a daemon that leaves the list and
  comes back is read again; a failed read is asked again on the next list change
- Red: `Expected number of calls: 2 / Received number of calls: 1` (both)
- Green: client jest `1065 passed`; lint 0; typecheck 0; Chromium settings, settings-tokens, topbar,
  navigation, daemons `21 passed`

## M3b

### C1 — T074–T079 NewSessionFab, NavigationDrawer, ModalDrawer

- Test: `tests/components/NewSessionFab.test.tsx` (4), `NavigationDrawer.test.tsx` (2),
  `ModalDrawer.test.tsx` (5)
- Red: `Cannot find module '../../src/components/NewSessionFab'` (and the two others)
- Green: `tests/components` 51 passed

### C2 — T080, T083 history: `?changes=`, `&file=`, the modal drawer's entry

- Test: `tests/navigation/history.test.ts` (7 new)
- Red: 7 failed (`result.current.openChanges is not a function` and the like)
- Green: 12 passed

### C3 — T081, T084, T086, T087, T090, T091 shell, phone levels, session header

- Test: `tests/shell/AppShell.test.tsx` (navigation drawer 4, phone levels 6), `tests/session/sessionHeader.test.tsx` (3)
- Red (written with the shell rewrite; proved red afterwards, review B r1 F1): the C3 tests run against origin/main's `AppShell.tsx` and `SessionContent.tsx` — 12 failed, 14 passed: navigation drawer 4 (FAB first, disabled reason, opens New session, document order), phone levels 4 (modal drawer from the icon, session alone with back arrow, drawer choice closes it, widening keeps the session), session header 3 (back arrow, breadcrumb, overflow menu), and the sidebar toggle. The scroll-offset tests pass on both (the restore lives in `index.tsx`; asserted in e2e)
- The first green run found a real fault: the modal drawer in Paper's portal lost the translator and API providers, fixed by rendering it in place
- Green: client jest 1097 passed; lint 0; typecheck 0

### C4 — T082, T085, T088, T089, T095 e2e (red proved afterwards, review B r1 F2)

- Test: `e2e/phone.spec.ts`, `e2e/md3.spec.ts`, `e2e/screenshots.spec.ts` geometry gates, `e2e/pseudo.spec.ts`
- Red: Chromium against a mock export of origin/main (5e93c69f2): 31 failed, 16 passed. Failing: every phone.spec test (header at top, back arrow / browser Back scroll, FAB clear of the last row, modal drawer focus, drawer choice, Changes file level — T082/T085), md3.spec modal drawer axe, distinct tones, text buttons, theme switch, focus order (T088), the screenshots geometry gates at 1440 and 390 (T089), and pseudo.spec's drawer/modal drawer/session header case (T095) with four older pseudo cases that now open the tree from the drawer. md3's per-view filled-button and axe cases pass on both (no regression to catch there)
- Green: Chromium mock e2e (phone, md3) 25 passed at the fix commit

### C5 — review A r1 fixes (F1, F5, F6, F7 history; F4 Changes)

- Test: `tests/navigation/history.test.ts` (4 new), `e2e/phone.spec.ts` F1 and F4
- Red: against the round-1 `history.ts`, 4 failed (F1 opened the session below; F5 two `back()` calls; F6 and F7 no `back()`). F4 e2e against the round-1 build: the list not shown. The F1 e2e passed on the round-1 build too (the drawer's replace hides it); the jest case is its red
- Green: history 16 passed; client jest all green; phone/md3 25 passed
- Not tested automatically: F2 (Tab trap under a dialog: web-only `document` listener, no jsdom suite for it), F3 (no mock review comment on a narrow Changes), F8, the slide animation

### C6 — M4a T097-T106 (tests written alongside the code)

- Test: `tests/sidebar/tree.test.ts` (9), `tests/components/TreeView.test.tsx` (6), `tests/sidebar/Sidebar.test.tsx` (6), `e2e/sidebar.spec.ts` (7)
- Red: not run first. Every new test imports `tree.ts`, `TreeView.tsx` or `SidebarFilter`, none of which exist on origin/main (40c0eec1c), so each fails there at import; the e2e cases look for `sidebar-tree`, absent there. First runs did fail for real reasons and were fixed: a wrong expected order in TreeView's re-render case, Left on an open `default` row (closes it before moving to the parent), the filter's search icon rendered as an unnamed button (axe `button-name`)
- Green: client jest 1121 passed; lint 0; typecheck 0; Chromium mock e2e (md3, dialogs, pseudo, smoke, sidebar) 53 passed

### C7 — M4b T107-T119 and the auto-expand

- Test: `tests/components/{ResizeHandle,NavigationRail,ShortcutSheet}.test.tsx`, `tests/navigation/shortcuts.test.ts`, `IconAction`/`NewSessionFab` tooltip cases, `tests/sidebar/tree.test.ts` `ancestorKeys`; e2e `drawer.spec.ts` (7), `shortcuts.spec.ts` (7), `screenshots.spec.ts` rail gate (2), `sidebar.spec.ts` auto-expand and sticky header, `pseudo.spec.ts` tree/rail/sheet
- Red: jest run before the components existed: ResizeHandle, NavigationRail, ShortcutSheet failed at import; the catalog-label, `ancestorKeys`, IconAction and FAB tooltip cases failed (5). `shortcuts.ts` was written just before its test, so its matcher cases passed on first run. The auto-expand e2e failed against a build with the effect disabled (feature-2 stayed closed). The drawer drag e2e failed for a real reason first (PanResponder lost the drag), fixed by pointer capture
- Green: client jest 1160 passed; lint 0; typecheck 0; Chromium mock e2e drawer, shortcuts, sidebar, screenshots, pseudo green
