# The web client

The browser client (#1735) is a React Native app built with Expo and exported for the web. It
lives beside the Rust workspace as a pnpm workspace (`package.json`, `pnpm-workspace.yaml`).

## Layout

| Path | What it holds |
|---|---|
| `apps/client/app/` | expo-router routes: `sign-in`, the signed-in group `(app)/` (`index` and `coordinator`: the coordinator desk; `sessions`: the sidebar and Overview; `settings`), the dev `spike` |
| `apps/client/src/features/<domain>/` | the screens and components of one product domain: `sessions`, `workspaces`, `coordination`, `review`, `trackers`, `fleet`, `access`; `platform` holds the shell around them (sidebar, navigation, Overview, settings page) |
| `apps/client/src/features/access/` | also the in-memory session store and the route guard; no token reaches web storage |
| `apps/client/src/ui/` | the shared building blocks: only components that more than one domain uses. A component one domain uses lives in that domain |
| `apps/client/src/platform/` | browser wrappers, and `api/`: `ApiProvider` and `select.ts`, the one place that picks the mock or the real client |
| `apps/client/src/i18n/` | the catalogs (`en.json`, `pl.json`), the locale store and the computed pseudo-locale |
| `apps/client/src/theme/` | the Material 3 theme built from the generated tokens ([client theme](client-theme.md)) |
| `apps/client/tests/` | Jest (component and unit tests), in the same folders as `src/` |
| `apps/client/e2e/` | Playwright: smoke, pseudo-locale and screenshot specs, and the static server they use |
| `packages/protocol/` | `@micold/protocol`: the API types and interface, and the mock under `@micold/protocol/mock` |
| `scripts/checks/bundle-check.mjs` | fails on the mock, or a terminal emulator other than the reviewed xterm.js pins (#2061), in the export or `pnpm-lock.yaml` |

## The sidebar tree

`features/platform/sidebar/`: daemon › project › worktree › session. Levels differ by a D, P or W badge
(`LevelBadge`), weight, indent and a guide line, and a legend under the tree names the badges. `TreeView`
keeps its own row, not `AppListRow`, because it carries the tree ARIA and keyboard behaviour and any depth;
it takes the same height, radius, selection colour and state layers from the kit and tokens. Row icon
buttons are compact (32 px).

## Tasks

| Task | Does |
|---|---|
| `mise run client-start` (alias `mise run web`) | install, then the Expo dev server for the web against a real orchestrator (`EXPO_PUBLIC_ORCHESTRATOR_URL`, default `ws://127.0.0.1:8730/api/ws`); open the URL it prints |
| `mise run client-web-mock` | the same dev server against the in-memory mock, no orchestrator |
| `mise run local-stack` | the orchestrator and the web export in a kind cluster, published on `127.0.0.1`, [user guide](../user-guide/web-client.md); returns once up, `mise run local-stack-down` removes it |
| `mise run client-test` | install, lint, typecheck, Jest with coverage |
| `mise run client-web` | the production web export into `apps/client/dist` |
| `mise run client-e2e` | the mock export into `apps/client/dist-mock`, then Playwright in Chromium, Firefox and WebKit |
| `mise run client-e2e-real` | the real export, then seven Playwright cases in Chromium, each against a real orchestrator and daemon: a worker setting confirmed and reverted with a played cluster (#2996), a refused start on its card (#3060), **Go on** for a worker's fix with a scripted GitHub (#3072), a released task's Token use after a restart (#3141), a task's steps followed in two windows with a refused report (#3061), a project's flow in its settings before and after a mistake is merged (#3061), and **Send now** to an agent whose command runs (#3218); on demand, not in CI |
| `mise run client-visual` | the mock export, then the Chromium pixel diff of the key screens against baselines you captured from the merge base ([UI design rules](ui-design-rules.md#guards-ci)) |

`mise run client-e2e` installs the browsers without their system libraries. On a fresh Linux
machine, run `pnpm --filter @micold/client exec playwright install --with-deps chromium firefox
webkit` once (it needs `sudo` for the apt packages); CI's `web client e2e` jobs do this every run (each installs its own browser).

Screenshots for the visual pass (1280, 800 and 390 px, light and dark) land in
`apps/client/e2e/screenshots-out/` (gitignored); CI uploads them as the `client-e2e-<browser>` artifacts (one per browser).
`apps/client/e2e/screenshots/` holds the recorded set of the last visual pass; copy a new run over
it only when you record a new pass. Where the Playwright
browsers cannot be downloaded, `PW_CHROMIUM_CHANNEL=chrome pnpm --filter @micold/client exec
playwright test --project=chromium` runs against an installed Chrome.

CI's `web client` job runs the tests, the bundle check on the production export, and checks that a
mock export fails it. The Playwright specs run in their own `web client e2e (<browser>)` jobs, one per
browser in parallel (#2618), each caching its browser under `~/.cache/ms-playwright` keyed on the browser and `pnpm-lock.yaml`, so the download stays out of the
`web client` job's ten minutes (SC-005).

Two checks differ by browser: the 100 ms state-change bound (SC-002) is asserted in Chromium only,
the reference browser, while Firefox and WebKit check that every row keeps its place. The keyboard
test presses Option+Tab in WebKit on macOS, where plain Tab skips buttons; on Linux (CI) it presses
Tab in all three browsers.

## The mock switch

`EXPO_PUBLIC_API_MODE` is inlined at build time. `mock` (`pnpm start:mock`, `web:export:mock`) loads
`@micold/protocol/mock`, an in-memory orchestrator and auth service with a fixed fixture, and exposes
its control as `globalThis.__micoldMock` for Playwright (push a change, refuse a sign-in, drop the
connection). Any other value (the default) selects the real client over `/api/ws` and leaves the mock out of the bundle; the bundle check proves it by the
`__MICOLD_MOCK__` sentinel. The pseudo-locale is offered only in mock and dev builds.

`EXPO_PUBLIC_E2E=1` keeps the terminal's `.xterm` test hook in the bundle; production builds leave
it out (`pnpm --filter @micold/client web:export:e2e`). `web:export` stays the production build. The
browser tests run against the mock API only (#2826); the kind jobs cover the real stack.

## The protocol package stand-in

`@micold/protocol` is hand-written for now: the types follow the orchestrator API contract
(`specs/1735-rn-client-scaffold/contracts/`), and the app reaches the API only through the `Api`
interface from `useApi()`.

## The real client (#1732)

`@micold/protocol/real` implements `OrchestratorApi` over `/api/ws`: `BrowserTransport` (the one
browser-specific seam: close codes, `visibilitychange`), `RealOrchestratorApi` (subscribe, resume from
`{epoch, seq}`, ping every 20 s, backoff of 500 ms to 15 s with full jitter, `offline` after 8
attempts) and a local auth stand-in, since the API has no sign-in until #1733. `select.ts` returns it
in every build but `EXPO_PUBLIC_API_MODE=mock`; the types are generated from the Rust ones
(`mise run api-types`). The mock stays for Jest and Playwright; the bundle check keeps it out of the
production export.

## UI design rules

Every screen follows the [UI design rules](ui-design-rules.md) (layout L1 Focus, theme A): spacing, type roles,
radii, colour roles and per-component rules. Read them before changing anything visual.

The primitives kit (`AppText`, `AppSpan`, `AppButton`, `AppTextField`, `AppCard`, `AppPill`, `AppChip`, `AppListRow`, `AppBanner`, `AppDialog`) lives in
`apps/client/src/ui/` and is imported from `src/ui`; see [Primitives kit](ui-design-rules.md#primitives-kit).

### Dialogs and menus

A dialog is an `AppDialog` with `title` and `actions` props and its content as direct children; a part that may be
taller than the window goes in an `AppDialogScroll`. `ConfirmDialog` asks for a confirmation (`destructive` when it
removes something). Menus are `OverflowMenu` (actions) and `SelectField` (a value), never Paper's `Menu`;
`tests/lint/kitOnly.test.ts` keeps Paper's `Dialog`, `Menu` and `Searchbar` inside the kit.

### Settings

`features/platform/settings/SettingsPage.tsx` draws the sections as `AppTabs` over an `AppTabPanel` each. The address is
the only selection: a pick calls `router.setParams`, never `replace`, which would build the page anew. A section is built
when its tab is first opened and then stays mounted and hidden, so its unsaved text and its saves stay; a part that works
on a timer reads `useShown()` (`src/platform/shown.ts`). To add a section, add its id, its title and its body there; its
own reads start on its first opening. A read goes through `useRead` (`src/platform/api/useRead.ts`): it asks when its
panel is first shown, keeps its value while it is read again (`reload()`), takes a save's answer (`set()`) and asks
again on a return only after a failure. What two sections share is a `useLazyRead` above the panels, which each of them
asks for with `useEnsured` (the token list). Every part that waits says so: put a `ReadNote` with the read and the part's
title where its data will be (the indicator, then the reason when it failed), an `AppLoading` where there is no `useRead`
behind it, and a `SnapshotNote` (`platform/sidebar/`) for what comes with the first snapshot. Give the `ReadNote`
`onRetry` only outside the tabs, as on a viewer's page: under a tab, opening it again asks again. A `SnapshotNote` has
a retry too, except once the app has stopped trying to connect: the connection banner's Retry is the one to press then.
`control.requestLog()` of the mock names the requests sent, so a test sees that a section asks for nothing early;
`control.holdRequests(names)` holds their answers back until `releaseRequests()`. A test of a section renders it with
`openSections` (`tests/support/settings.tsx`), a test of what hiding and showing it does with `openPanels`, and
`checkRead` (`tests/support/reads.ts`) walks a read through its wait, its failure and its return.
A section is a card (`SettingsCard level="section"`); a group is a block under a divider, never a second card.
A full-width card puts its groups in `SettingsColumns` (CSS columns: the groups stay siblings, so a resize keeps
unsaved edits; `weight` balances them). `e2e/settings-layout.spec.ts` pins the columns, `e2e/settings-tabs.spec.ts` the tabs.

### Shell chrome

The regions, in Tab order (`AppShell`): the 48 px top bar, then the side column, then the content pane. From 600 px
the side column is `NavigationDrawer` (240 to 480 px, resized with `ResizeHandle`, collapsed to the 80 px
`NavigationRail`, a `navigation` landmark); below 600 px it is `ModalDrawer`, opened by the navigation icon. A
session's changes open in their own panel on the right where there is room (see *Changes view*).

Drawer and rail are flat with a 1 px `outlineVariant` edge. The rail's selected destination is one
`primaryContainer` tile (`shape.medium`) holding its icon and label, and its New session button is flat with
the same corner. `e2e/geometry.spec.ts` (*the frame at …*) checks the regions at 1280 and 390 px.

`features/platform/shell/` holds the top bar (`TopAppBar`: navigation icon and home link; `ContextBar` fills the rest
from the slot in `barSlot.tsx`, where screens publish their identity, state, views, details and menu with
`useBarPart`; `barFit.ts` says what is given up when room runs out), the connection banner (an `AppBanner` above the screen) and the shortcut sheet;
The status is `features/coordination/desk/DeskStatus.tsx`: one line at the foot of the sidebar (the coordinator list, and
All sessions' tree through `useShellDrawer`), and a mark in the collapsed rail's `foot`, both opening one `AppPopover`.
It reads plan usage through `usePlanUsages`, in `features/platform/navigation/PlanUsageStatus.tsx`.

### Transcript and tool cards

`features/sessions/transcript/TranscriptView.tsx` puts the conversation in a centred column of
`COLUMN_WIDTH` (720 px, R-TCARD-1); the composer spans the pane, as does the `AppBanner` that says why a
transcript is disconnected or was refused. The start and the end of a transcript stay in the conversation: opening, empty,
closed. A `ToolCard` derives its fold from the call's status (a failed one is open) until the reader presses it; from
then on their choice stands. Markdown text is `AppText`, its emphasis, code and links `AppSpan` inside it.
`e2e/geometry.spec.ts` pins the column, `e2e/transcript-state.spec.ts` the open failed card and the banner.

### Composer

`features/sessions/transcript/Composer.tsx` is one `shape.large` box (R-COMP-1, `composer-box`): a `bare` `AppTextField` above one
row of controls. Attach, Commands, Mode, Effort and Model are `AppChip`s (a choice is a `ChoiceChip`, an `AppChip` over an `AppMenu`),
then come the large-editor icon button and Send. In a box narrower than `COMPOSER_ROW_MIN` the row is `+` (an `OverflowMenu`), Model and
Send. The command list, the pictures, the refusals, the disconnected message and the key hint are above the box. The hint's line keeps its
height while the field is unfocused, so a blur moves nothing. `e2e/geometry.spec.ts` pins the row.
While a turn runs, Stop is over the end of the wide row's last line and takes no width of it, so that it wraps nothing in any font or language;
the model chip gives way to it (`e2e/desk-bottom.spec.ts`).

The composer is two scroll areas: `composer-notes`, what it has to say, above `composer-scroll` with the box. When height is
short they give way in this order, so that the whole box stays in view: the conversation (no least height while there are notes,
or in a view under `TRANSCRIPT_LOW_HEIGHT`), then the notes down to `COMPOSER_NOTES_MIN` or what the box
leaves, then the box, which scrolls in its own area to its row of controls. One whole notice or command (`COMPOSER_NOTICE_MIN`,
`COMPOSER_COMMAND_MIN`) stays above even then. The constants are in `src/theme/layout.ts`, with what they were
measured from; `e2e/desk-bottom.spec.ts` E12 and E14 pin the result.

### Changes view

`features/review/` holds the diff view. `app/(app)/sessions.tsx` shows it in `ChangesPanel` (400 px, on the right,
beside the list or the session) when the content pane passes `fitsBeside`, else in place of them. The address keeps
the session behind it (`?session=…&changes=…`, `features/platform/navigation/history.ts`). In the panel
`ChangesView` gets no `onFile`, so the list sits above the diff with no file level. A failed or stale read is an
`AppBanner`; the one primary button is **Send to session**. `e2e/changes.spec.ts` covers the panel.

### Board, All sessions and runs

The board and the children page (`features/coordination/`), All sessions (`features/platform/overview/`) and a
worktree's Runs screen (`features/coordination/runs/`) use the kit (#2381 M5.8). A board item and an overview
card are `AppCard`s; a column of the board stays a bordered region, not a card. Empty All sessions and an empty
Runs screen are `EmptyState`s. A mark is `Mark` (`muted` or `danger`). A pull request is an `AppChip` with
`role="link"`, or `role="text"` when it has no page. A heading in the board's outline passes `level` to
`AppText`. The desk's count badges and its segmented tabs are still Paper's.


### No daemon online

`features/fleet/noDaemon.ts` says why no daemon is online: `waiting` (one is on its way, or the state is not known yet), `failed`
(the start failed, with its reason; it is tried again) or `none` (none is connected and the orchestrator makes none). `NoDaemonNotice`
draws it in place of the content (Overview, desk, **Add project**, **New session**, Settings › Integrations); a control or a tooltip
with room for one line uses `useNoDaemonTitle()`. In a dialog pass `t` and `state` in, since a Paper `Portal` keeps only the theme.
The mock shows each state with `?mock-daemons=waiting|failed|none`; `e2e/no-daemon.spec.ts` covers them.

### Setup and onboarding

`app/sign-in.tsx` is one flat `AppCard`, centred, at most 400 px wide. With one configured provider its button is
`primary`; with several they are all `tonal`, so that none is favoured. A failed load or sign-in is an error
`AppBanner` holding the retry. A build without a client shows an error `AppBanner` (`platform/api/ApiProvider.tsx`).
