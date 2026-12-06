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

