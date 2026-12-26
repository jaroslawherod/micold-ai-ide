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

`features/platform/settings/SettingsPage.tsx` draws the section index as tabs (`SectionIndex`) over one scrolling grid.
A section is a card (`SettingsCard level="section"`); a group is a block under a divider, never a second card. The
sections in `SHORT` share a row two at a time (`rowsOf`), and `topsOf` / `currentSection` follow rows, not cards.
A full-width card puts its groups in `SettingsColumns` (CSS columns: the groups stay siblings, so a resize keeps
unsaved edits; `weight` balances them). `e2e/settings-layout.spec.ts` pins the grid.

### Shell chrome

`features/platform/shell/` holds the top bar (`TopAppBar`: navigation icon, home link with a `titleSmall` title, then
the actions), the connection banner (an `AppBanner` above the screen) and the shortcut sheet;
`features/platform/navigation/` holds the status bar (flat, `surfaceContainer`, a top border) and the quick switcher.

### Transcript and tool cards

`features/sessions/transcript/TranscriptView.tsx` puts the conversation and the composer in one centred column of
`COLUMN_WIDTH` (720 px, R-TCARD-1); the header, and the `AppBanner` that says why a transcript is disconnected or was
refused, span the pane above it. The start and the end of a transcript stay in the conversation: opening, empty,
closed. A `ToolCard` derives its fold from the call's status (a failed one is open) until the reader presses it; from
then on their choice stands. Markdown text is `AppText`, its emphasis, code and links `AppSpan` inside it.
`e2e/geometry.spec.ts` pins the column, `e2e/transcript-state.spec.ts` the open failed card and the banner.

### Composer

`features/sessions/transcript/Composer.tsx` is one `shape.large` box (R-COMP-1): a `bare` `AppTextField` above one
row of the Model, Mode and Effort chips (`ChoiceChip`, an `AppChip` over an `AppMenu`), Attach as the same
`AppChip`, the slash-command and large-editor icon buttons, the key hint and Send. The command list, the
disconnected message and the refusals are below the box. The hint keeps its room while the field is unfocused, so a
blur moves nothing; with no room left on the line it goes under the chips. On a phone, and on the desk under a waiting item (`tight`),
the row is one line that scrolls sideways, without the hint.
`e2e/geometry.spec.ts` pins the row.

### Changes view

`features/review/` holds the diff view. `app/(app)/sessions.tsx` shows it in `ChangesPanel` (400 px, on the right,
beside the list or the session) when the content pane passes `fitsBeside`, else in place of them. The address keeps
the session behind it (`?session=…&changes=…`, `features/platform/navigation/history.ts`). In the panel
`ChangesView` gets no `onFile`, so the list sits above the diff with no file level. A failed or stale read is an
`AppBanner`; the one primary button is **Send to session**. `e2e/changes.spec.ts` covers the panel.
