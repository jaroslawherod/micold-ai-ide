# Research: Web client usability improvements (2174)

Each decision names what was chosen, why, and what was rejected. Paths are repository-relative.

## R1. Where the parent link comes from, and its wire shape (FR-022)

**Decision**: Add `parent_dir: Option<String>` to the daemon wire type `WorktreeSnapshot`
(`crates/micold-core/src/protocol/messages.rs`), `#[serde(default, skip_serializing_if =
"Option::is_none")]`: the directory name of the worktree's **live** parent worktree, `None` when the
parent is the project root, the parent was removed, or no link is recorded. The daemon builds `WorktreeSnapshot` from
`catalog.worktree_parent_views` (`micold_core::worktree_parent::ParentView`) at two sites, and both
fill it: the live discovery overlay in `crates/micold-daemon/src/state.rs` (`project.worktrees =
discovered...`) and the catalog-only snapshot in `crates/micold-daemon/src/catalog.rs` (the
`WorktreeSnapshot { .. }` built before discovery has run), so a worktree is nested from the first
snapshot and never shows flat, then re-nests (FR-022). Both call one new helper in
`crates/micold-core/src/worktree_parent.rs`, `ParentView::wire(&self, display: impl Fn(&str) ->
String) -> (ParentLabel, Option<String>)`, which returns today's `label(display)` and `live_dir()`
together; it replaces the two copies of the `view.label(..)` closure. `ParentView::live_dir(&self) ->
Option<&str>` is `Some(name)` only when `!root` and the state is known, not removed. The other
`WorktreeSnapshot` struct literals gain `parent_dir: None`: `crates/micold-core/src/ssh/remote_path.rs`
(test fixture) and `crates/micold-core/tests/protocol_roundtrip.rs`. The orchestrator's snapshot
builder (`add_project` in `crates/micold-daemon/src/orchestrator/directory.rs`) maps it to a new
client-API field `Location.parent_id: Option<String>` (`crates/micold-core/src/client_api/messages.rs`,
same serde attributes) as `location_id(&project_id, Some(parent_dir))`, and only when that directory
is one of the same project's listed worktrees; otherwise `None`. `PROTOCOL_VERSION` goes 102 → 103
(`crates/micold-core/src/protocol/version.rs`, the schema hash moves); `MIN_COMPATIBLE_PROTOCOL_VERSION`
stays 97 because control frames are JSON (`protocol/envelope.rs`, `Encoding::Json`) and the field is
optional both ways. `scripts/api-types.sh` regenerates the schema and `generated/client-api.ts`.

**Rationale**: The existing `WorktreeSnapshot.parent` is a `ParentLabel` (display name and a removed
flag, spec 1857): a display name can be renamed and can collide with another worktree's, and the root
label `default` is a string a worktree could also carry, so the orchestrator cannot turn it into a
location id. The daemon already holds the directory name (`ParentView.name` before `label` maps it),
which is exactly what `location_id` needs. Filling only live parents makes FR-022's "removed parent →
under `default`" the daemon's answer and the client's fallback at once.

**Alternatives rejected**:
- *Resolve `ParentLabel.name` against display names in the orchestrator*: ambiguous on renames and
  duplicates; a worktree named `default` would be taken for the root.
- *Add the parent's `WorktreeId`*: ids are daemon-private (`worktree_parent::Ids`), the client never
  sees them; it would need a second mapping in the orchestrator.
- *Send `parent_dir` for removed parents too*: the client would have to tell removed from unlisted;
  the spec treats both the same (under `default`), so one rule on the daemon side is simpler.
- *Fill `parent_dir` only in the discovery overlay (`state.rs`)*: the catalog-only snapshot sent
  before discovery would carry no parent, so the tree would show flat and then re-nest.
- *Raise `MIN_COMPATIBLE_PROTOCOL_VERSION`*: nothing breaks for older peers; an old daemon simply
  sends no parent (FR-022, Edge Cases "Missing parent link").

## R2. Icons (FR-023–FR-026, FR-036, FR-038, FR-039)

**Decision**: Add `@expo/vector-icons` 15.1.1 (MIT, latest on npm 2026-12-05; peer `expo-font >=14`,
which the client has at ^58) to `apps/client`. React Native Paper 5 resolves its `icon` props through
`@expo/vector-icons/MaterialCommunityIcons` when it is installed (Paper's `MaterialCommunityIcon.tsx`
tries it second); today none of the three supported icon packages is installed, so Paper falls back to
a placeholder glyph. The icon font is bundled like Roboto and Fira Mono: its `.ttf` joins
`fontAssets` in `apps/client/src/platform/fonts.ts`, never loaded from a CDN (Principle IV).

**Rationale**: It is Paper's own icon set (spec Out of Scope keeps "the component library or its icon
set"), Expo's maintained package, and needs no Paper configuration.

**Alternatives rejected**: `@react-native-vector-icons/material-design-icons` 14.0.0 (Paper's first
choice, but its web font loading is bare React Native's, not Expo's); `@mdi/js` 7.4.47 SVG paths (needs
`react-native-svg` and a custom `settings.icon` renderer); Unicode glyphs as today (`STATUS_GLYPH` in
`Sidebar.tsx`), which cannot give the MD3 icon buttons the spec asks for.

## R3. Shared component set (FR-036, Principle VIII)

**Decision**: New typed-props components in `apps/client/src/components/` (contracts in
[contracts/client-ui.md](contracts/client-ui.md)), built on Paper where Paper has the piece:
`AppDialog` (Paper `Dialog` + Escape), `IconAction` (Paper `IconButton` + `Tooltip` + accessible name +
optional shortcut), `OverflowMenu` (Paper `Menu` + `IconButton` "dots-vertical"), `TopAppBar` (Paper
`Appbar.Header`, 48 px, scrolled-under tone), `NewSessionFab` (Paper `FAB` / `AnimatedFAB` extended and
icon-only), `NavigationRail` (custom: Paper has none), `ModalDrawer` (Paper `Portal` + scrim +
focus trap), `ResizeHandle` (custom), `TreeView` (custom), `ShortcutSheet` (on `AppDialog`),
`RelativeTime` (Text + Tooltip). Feature code composes these; no feature-local copies.

**Rationale**: Paper 5 already implements MD3 (A8): Appbar, FAB, IconButton, Tooltip, Menu, Chip,
Searchbar, Drawer.Item. Only the rail, the modal drawer's trap, the tree and the resize handle are
missing and must be built once, shared.

**Alternatives rejected**: a second component library (Out of Scope); styling `Button`s to look like
icon buttons (no tooltip or 48 px target, fails FR-039 and the a11y lint).

## R4. Escape on dialogs (FR-009, SC-004)

**Decision**: `AppDialog` wraps Paper `Dialog` and registers on open in a module-level dialog stack
(`apps/client/src/platform/dialogStack.ts`); one `keydown` listener on `window` calls the topmost
entry's `onDismiss` for `Escape` unless that entry is `busy`, then `preventDefault`s. `ModalDrawer`, `OverflowMenu` and
`ChoiceChip`'s menu register in the same stack while open (the file is an overlay stack: an entry is
`{ onDismiss, busy }`, whatever its kind), so one Escape closes only the topmost overlay, a menu open
inside a dialog closes before the dialog, and the shortcut gate below sees every overlay. Paper's
`Menu` also closes itself on a document `keyup` Escape; by then the stack has already dismissed it on
`keydown`, so that call is a no-op on a closed menu and the dialog beneath stays open. Every dialog
listed in US3 scenario 1 (New session, New worktree, Add project, Setup, Rename, End session, Forget
project, LargeEditor, QuickSwitcher, the shortcut sheet) moves to `AppDialog`. The existing
per-component Escape handlers (`QuickSwitcher.tsx:50`, `LargeEditor.tsx:26`) are removed in favour
of it. Safari's Escape-exits-fullscreen: the listener ignores a key event whose `defaultPrevented` is
already set and handles one press once (Edge Cases).

**Rationale**: Paper's `Modal` dismisses on Android Back (`BackHandler`), not on a web key. A stack
gives "only the topmost" for free, and `busy` mirrors each Cancel's disabled state.

**Alternatives rejected**: `onKeyPress` on each dialog's first input (lost when focus leaves the
input); a capture listener per dialog (all would close on one press).

## R5. Layout state and the phone levels (FR-005, FR-030, FR-038, FR-043; US2)

**Decision**: The home screen (`apps/client/app/(app)/index.tsx`) is split into a shell
(`src/features/shell/AppShell.tsx`: top app bar, drawer/rail or modal drawer, content slot, FAB) and
its content. Below `BREAKPOINT` (600 px, `src/theme/layout.ts`) the shell shows one level: the list
level is the Overview; the detail level is the open session (`?session=`, `useSessionHistory`) or
Changes. Changes gets a URL parameter `?changes=<locationId>` (and `&file=<path>` for the phone's file
level) handled beside `?session=` in `src/features/navigation/history.ts`, so browser Back returns to
the list (US2 scenario 2, FR-030). The list's scroll offset is saved on leave and restored on return
(`ScrollView` `contentOffset` kept in a ref keyed by level). The modal drawer is open/closed state in
the shell, pushed as a history entry (`#drawer`) so browser Back closes it without navigating.

**Rationale**: The URL already carries the open session (#2061 T087); extending it keeps Back/Forward
one mechanism. Today Changes is component state (`changesOf` in `index.tsx`), which Back cannot undo.

**Alternatives rejected**: expo-router nested stack routes per level (would remount the session pane
on every width change, losing terminal state, US2 scenario 3); CSS-only hiding of the sidebar (keeps
140 Tab stops and the 4,526 px offset).

## R6. Settings as a page (FR-013–FR-017; US4)

**Decision**: New route `apps/client/app/(app)/settings.tsx` (address `/settings`, section in
`?section=account|appearance|daemons|integrations|tokens`, default `account`), inside the same
`AuthGate`. `SettingsDialog.tsx` is deleted; its parts move: Account = signed-in identity
(`AuthService.currentSession().identity.name`) and Sign out; Appearance = Language (the existing
`LocalePicker`, moved from the header and `app/sign-in.tsx`) and Theme; Daemons = `DaemonConnections`
plus per-daemon default provider, the `worktreeGuard`, `notifications` and `saveTerminalHistory`
switches, `PromptTemplateField`, `EnvIncludeSettings`, `StartupScript`; Integrations = per-daemon
`pullRequests` (with its `settings-pr-off` "PR status off" hint), `githubIssues` and `jira` switches,
`LabelMappingEditor` and `JiraTokens`; Tokens = `OrchestratorGithubTokens`
and per-daemon `GithubTokens`. `DaemonSettingsSection.tsx` is split by section, keeping one
`getSettings` read per daemon; its `SWITCHES` table gains a section per entry (`daemons` or
`integrations`) and each section renders its own entries, so every switch (all six of
`DaemonSettingsSection.tsx:21-27`) keeps a home. An M3 jest test walks the sections of the Settings
page and asserts each `SWITCHES` key renders exactly once, and the `settings-pr-off` hint shows when
`pullRequests` is off. Wide: sections as a list beside the content; narrow: the list is a level
like the Overview. Every "last seen" uses `RelativeTime` (the translator's `formatSince`, full
`formatDateTime` in the tooltip), replacing `toLocaleString()` in `DaemonConnections.tsx:66`.

**Rationale**: A route gives the page its own address and browser Back (US4 scenario 1); Escape is
then nothing special (FR-009). The sections map 1:1 to what the dialog shows today (FR-013 "all
settings reachable").

**Alternatives rejected**: a full-screen dialog (no address, Back would not leave it); one long page
without sections (the issue's B4 asks for sections).

## R7. Browser preferences: theme and drawer (FR-016, FR-026, SC-008)

**Decision**: One zustand store `apps/client/src/platform/preferences.ts` built like
`src/i18n/localeStore.ts` (same `KeyValueStorage` interface and guarded reads/writes, extracted to
`src/platform/storage.ts` and reused by both): `theme: "system" | "light" | "dark"` under
`micold.theme` (default `system`), `drawerWidth` under `micold.drawer.width` (clamped 240–480, default
300, replacing the `SIDEBAR_WIDTH` constant), `drawerCollapsed` under `micold.drawer.collapsed`
(default `false`). The root layout (`app/_layout.tsx`) resolves the scheme as the preference, or the
existing `useColorScheme()` (live `matchMedia`) for `system`. Storage that throws leaves defaults for
the page's life (Edge Cases); a second tab reads the values at its next load (no `storage` event).

**Rationale**: Reuses the locale store's proven pattern; per-browser by design (A4, Principle IV:
nothing leaves the device).

**Alternatives rejected**: storing preferences on the orchestrator per account (A4 rules it out, and
it would make a local preference depend on a network service); a `storage` event listener for live
cross-tab sync (spec says last change wins at next load).

## R8. The sidebar tree (FR-018–FR-022, SC-003)

**Decision**: A pure model in `apps/client/src/features/sidebar/tree.ts`: `buildTree(snapshot)` →
rows daemon › project › worktree (nested by `Location.parentId` under the project's `default`
location, which is the root; a missing or unknown parent id, or one in another project, nests under
`default`; the wire does not rule out a cycle, so the builder breaks one by nesting the first
worktree it revisits under `default`) › session. `visibleRows(tree, expanded, filter)`
flattens it: the filter keeps matching rows and their ancestors and forces them open; clearing it
restores the saved `expanded` set. `TreeView` (shared) renders the flat list with `role="tree"` /
`"treeitem"`, `aria-level`, `aria-expanded`, a roving `tabIndex` (one Tab stop), and the key map of
US6 scenario 2. Focus stays on the same row key when the snapshot moves it (Edge Cases); when the
focused row disappears, focus goes to its parent row. `sidebarTree` in `store.ts` stays for the
Overview and `orderIndex` (Alt+Up/Down order then follows the tree's visible order).

**Rationale**: Keeping the model pure makes FR-020 and FR-022 jest-testable without rendering; the
WAI-ARIA tree pattern is what "one Tab stop + arrows" means.

**Alternatives rejected**: a virtualised list library (new dependency; trees here are hundreds of
rows at most); nested focusable `View`s (each a Tab stop, the 140-stop problem).

## R9. Resizable drawer and rail (FR-026, FR-042)

**Decision**: `ResizeHandle` is a 8 px wide focusable `View` at the drawer's end edge with
`role="separator"`, `aria-orientation="vertical"`, `aria-valuemin/max/now`; pointer drag through
React Native's `PanResponder` (works on web through react-native-web), keyboard Left/Right in 16 px
steps (mirrored under RTL: `I18nManager.isRTL` flips the sign), Home/End to the bounds. The width is
written to the preference store on release. Collapsing swaps the drawer for `NavigationRail` (80 px);
the navigation icon toggles it on wide screens. Geometry: 1440 − 300 drawer − 1 divider = 1139 ≥ 1100;
1440 − 80 rail − 1 = 1359 ≥ 1340 (FR-042).

**Alternatives rejected**: CSS `resize` (web-only, no keyboard, no clamp); a slider in Settings (not
the "drag the edge" the spec asks for).

## R10. Shortcuts (FR-031–FR-033, SC-010)

**Decision**: One registry `apps/client/src/features/navigation/shortcuts.ts` listing every shortcut
(id, label message id, display keys for macOS and others, matcher). The existing matchers move into it
(`isSessionStepKey` from `keys.ts`, Ctrl/Cmd+K from `QuickSwitcher.tsx`, Ctrl/Cmd+Enter as a
display-only entry for the composer). New: `?` matched on `KeyboardEvent.key === "?"` (the typed
character, layout-independent, Edge Cases) and Alt+N matched on `code === "KeyN"` with `altKey` and no
Ctrl/Meta/Shift (FR-033, decisions D9/D10). Both are ignored when the event target is a text field or
any overlay is open (`dialogStack` non-empty: a dialog, the
modal drawer, an overflow menu or a chip menu). `ShortcutSheet` renders the registry, so SC-010 is true by
construction; `IconAction`'s `shortcut` prop takes a registry id and appends its display keys to the
tooltip (FR-032). macOS is detected once in `src/platform/` (`navigator.platform`/`userAgentData`)
for "Cmd"/"Option" labels.

**Alternatives rejected**: matching `key === "n"` with Alt (Option+N is a dead key on macOS and gives
"ñ"); listing shortcuts by hand in the sheet (drifts from the handlers).

## R11. Needs-you and triage (FR-002–FR-004, SC-001)

**Decision**: `apps/client/src/features/attention/attention.ts` gains `needsYou(session, open)`:
`(state === "waiting" || attention === true) && id !== open`. `attentionSessions` is redefined on it,
and the status bar (`StatusBar.tsx`), the Overview's first group and the "Need you" jump all call it.
`triageGroup(session)` maps state to `needs-you | errors | working | idle` (needs-you first;
`stopped` → idle, A6). The Overview shows counts on top and groups of session-carrying cards; a card
appears in the group of its most urgent session, and its session lines in that order. The status bar's
count becomes a button (`IconAction`-free text button inside the status bar, the view's single text
button there) opening the first needs-you session at press time.

**Alternatives rejected**: renaming the waiting state (A1); grouping cards by worktree only (no
triage); a separate count in the status bar (the mismatch SC-001 fixes).
**Bugfix**: 2026-12-27 — [BUG-3075] The waiting-or-flagged rule is limited by FR-002 for workers and
stopped sessions.

## R12. Test layers

**Decision**: Rust: `micold-core` unit tests for `ParentView::live_dir`, the protocol roundtrip and
schema hash, `client_api_schema.rs`/`client_api_vectors.rs`; a directory-level test of `add_project`
filling `parent_id`; `crates/micold-daemon/tests/orchestrator/ws_projects.rs` gains a socket test that
a worktree created from another arrives with its parent's location id. Client: jest + Testing Library
under `apps/client/tests/` for models (tree, needs-you, triage, preferences, shortcuts, dialog stack)
and components; Playwright mock e2e (`apps/client/e2e/`, Chromium, Firefox, WebKit) for Escape,
keyboard, persistence across reload and RTL; geometry gates in `e2e/screenshots.spec.ts` (Chromium,
1440 × 900 and 390 wide, light and dark: top bar ≤ 48 px, content ≥ 1100/1340 px, chrome ≤ 112 px,
session header in view at 390 px); `@axe-core/playwright` for contrast and names (SC-013); an ESLint
`no-restricted-syntax` rule against colour literals outside `src/theme/` (SC-014); quickstart §B for
the visual pass. The i18n catalog parity test already covers new keys (SC-009).

**Rationale**: Each requirement is tested at the cheapest layer that can see it: logic in Rust and
jest, browser key handling and focus in Playwright across the three engines, pixels in Chromium
geometry gates, and only taste (tones, spacing) in the manual pass.

**Alternatives rejected**: screenshot diffing for the MD3 look (brittle across fonts and engines; the
geometry gates and axe check the measurable parts, quickstart §B the rest); running geometry gates in
all three browsers (layout is engine-independent here and it triples the slowest suite); testing the
parent link only in the client mock (would not catch the daemon's two fill sites or the protocol bump).
