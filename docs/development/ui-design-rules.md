# UI design rules

The rules every screen of the micold client follows (#2381). They describe the approved look: layout
**L1 Focus**, **theme A** (warm neutrals, one muted green accent, soft radii, relaxed spacing, a
bundled UI font). The mockups in `specs/2381-ui-design-rules/mockups/` (`layout-1.html`) are the
reference; where this page and a mockup disagree, the mockup wins and this page is the bug. For the composer and
the desk's status the reference is `specs/3030-desk-bottom/design/approved.md` instead. The Settings page shows one
section at a time under its tabs, not the mockup's grid of all of them (asked for in #3109). A `ReadNote` under one of
those tabs has no retry (R-STATE-3), since opening its tab again asks again; the project list, the worker settings,
what comes with the first snapshot and a viewer's page, which has no tabs, keep theirs. A change to the look itself
needs the user's approval.

Values live in the Rust token source (`crates/micold-core/src/platform/tokens/`) and reach the client as
`apps/client/src/theme/tokens.generated.ts` (see [the web client](client.md#generated-files)). A screen
never states a number or a colour: it names a token. Each rule has an id (`R-SPACE-1`) so a review
can cite it.

## Principles

- **R-PRIN-1 Calm.** Few colours, flat surfaces, one accent. Nothing moves or glows without a reason.
- **R-PRIN-2 Focus on the conversation and the work.** Prose keeps a readable width;
  wide content, boards, tables and card grids use the whole pane; details (changes, files) open in a drawer on demand; chrome stays slim: one top bar per screen, no header rows under it.
- **R-PRIN-3 Clear hierarchy.** One title per region, secondary text visibly quieter, one primary
  action per view.
- **R-PRIN-4 Generous, even spacing.** Gaps come from the scale; equal things have equal gaps.
- **R-PRIN-5 Labelled structure.** The tree shows daemon, project and worktree as visibly different
  levels; every region has a purpose a user can name.

## Spacing scale

Multiples of a 5 px unit. Padding, margin and gap use only these steps.

| Token | px | Use |
|---|---|---|
| `spacing.xs` | 5 | icon-to-label gap, tight rows |
| `spacing.sm` | 10 | control padding, gap between related items |
| `spacing.md` | 15 | card padding, gap between groups |
| `spacing.lg` | 20 | region padding, dialog padding |
| `spacing.xl` | 30 | page gutters, space between sections |

- **R-SPACE-1** No raw padding, margin or gap numbers; no off-scale values. 0 is allowed.
- **R-SPACE-2** Inside a component use `sm`/`md`; between components use `md`/`lg`; between sections `xl`.
- **R-SPACE-3** Do not mix gaps in one list: every row of a list has the same gap.

## Type scale and roles

The font is Inter (see *Font*), code is Fira Mono. A text site selects a role by name; it never
states a size, line height or weight.

| Role | Size / line | Weight | Used for |
|---|---|---|---|
| `titleLarge` | 20 / 28 | 600 | screen and dialog titles |
| `titleMedium` | 16 / 24 | 600 | card and section titles |
| `titleSmall` | 14 / 20 | 600 | list group headings, form labels that lead a block |
| `bodyLarge` | 16 / 24 | 400 | the transcript's message text |
| `bodyMedium` | 14 / 21 | 400 | **default** text: inputs, list rows, descriptions |
| `bodySmall` | 12 / 18 | 400 | secondary text only: paths, timestamps, helper text |
| `labelLarge` | 14 / 20 | 500 | button text |
| `labelMedium` | 12 / 16 | 500 | chip text |
| `labelSmall` | 11 / 16 | 500 | badges, captions |

- **R-TYPE-1** Default text is `bodyMedium`. `bodySmall` is for secondary text, never the default.
- **R-TYPE-2** At most three roles on one card; one title per region.
- **R-TYPE-3** Code, paths in code context and diffs use the mono family at `bodySmall` size.
- **R-TYPE-4** Colour carries emphasis for secondary text (`onSurfaceVariant`), not a smaller size.
- The `display*` and `headline*` roles stay in the token set and are not used by app screens.

## Radius and elevation

| Token | px | Use |
|---|---|---|
| `shape.none` | 0 | full-bleed regions, the terminal |
| `shape.small` | 6 | chips, inputs, tooltips |
| `shape.medium` | 10 | buttons, cards, menus, list surfaces |
| `shape.large` | 16 | dialogs, panels, the composer |
| `shape.full` | pill | avatars, badges, status dots only |

- **R-SHAPE-1** No raw radii. A nested surface uses the same or a smaller radius than its parent.
- **R-ELEV-1** Flat by default: a surface is told from the page by its fill and a 1 px `outlineVariant`
  border, not a shadow. Levels 0 and 1 (page, cards, sidebar) have no shadow.
- **R-ELEV-2** Only things that float get a shadow: menus and popovers (level 2), dialogs and
  snackbars (level 3, `0 8px 28px`, alpha .14 light, .50 dark).
- **R-ELEV-3** A modal dims the page with the scrim: alpha .38 light, .55 dark.

## Colour roles

Colours are roles from the theme (`useTheme().colors`), never hex values outside `src/theme/`.

| Role (mockup name) | Theme role | Light | Dark |
|---|---|---|---|
| page | `background` / `surface` | #FAF9F6 | #1D1C1A |
| card surface | `surfaceContainerLow` | #FFFFFF | #252421 |
| subtle surface | `surfaceContainer` | #F2F0EA | #2D2C28 |
| border | `outlineVariant` | #E7E4DC | #3A3833 |
| text | `onSurface` | #2B2925 | #ECE9E2 |
| muted text | `onSurfaceVariant` | #5C574F | #C4BFB4 |
| accent | `primary` | #456459 | #8FB8A8 |
| accent soft | `primaryContainer` | #D5E5DD | #2A3A34 |
| error | `error` / `errorContainer` | #B0433A / #F8E7E4 | #E0796F / #3B2724 |
| warning | `warning` | #A8741A | #D4A24E |
| success | `success` | #4A8A58 | #7AB887 |
| diff added / removed | `diffAdded` / `diffRemoved` | #E6F2E8 / #F8E6E3 | #243528 / #3A2622 |

(The accent, muted text and outline differ slightly from the mockup (#4A6B60, #79746B/#9B968B, soft accent #E3ECE8) so every pair passes the token crate's contrast tests with a state layer on top.)

- **R-COLOR-1** `primary` is used sparingly: the one primary button, the selected item, the focus
  ring, links. Never as a large fill or decoration.
- **R-COLOR-2** Status colours (error, warning, success) mean state and nothing else.
- **R-COLOR-3** Text and icons read at least 4.5:1, borders and focus rings at least 3:1 (the
  contrast tests of the token crate enforce the pairs).
- **R-COLOR-4** Never rely on colour alone: a status also has an icon or a word.
- **R-COLOR-5** The focus ring is a 2 px `primary` outline (`useFocusRing`), 2 px outside its control. A control that
  fills a bar, a row or a card draws it `inset` (icon buttons, the home link, list and tree rows): 1 px inside its edge. Outside, it
  would be cut off (`e2e/focus-ring.spec.ts`). Chips draw it 1 px outside, to fit the top bar on a phone.

## Density

- **R-DENS-1** Relaxed. A list row is at least 30 px tall; a touch target at least 40 px (the icon buttons in tree rows are 32 px).
- **R-DENS-2** The tree (sidebar) is the only compact surface; it keeps the `bodySmall` size and
  `spacing.xs` row gaps, and keeps its level cues (daemon, project, worktree) when text is truncated.

## Iconography

- **R-ICON-1** One family: Material Community Icons through Paper's `icon` props; outlined style.
- **R-ICON-2** Sizes 16 (inline with text), 20 (controls), 24 (toolbars); colour from the text role
  of the surface. An icon-only control has an accessible label.

## Motion

- **R-MOTION-1** Use the duration tokens `short2` to `medium2` (100 to 300 ms) and the `standard`
  easing; nothing longer.
- **R-MOTION-2** Motion explains a change (a drawer opening, a card folding), never decorates.
- **R-MOTION-3** Respect reduced motion: no movement, only fades or none.

## Light and dark

- **R-THEME-1** Every screen works in both schemes from the same roles; no per-scheme conditionals
  in a screen.
- **R-THEME-2** Dark is not inverted light: surfaces step lighter with elevation, the accent is the
  lighter green, shadows are stronger.

## Empty, loading and error states

- **R-STATE-1 Empty:** an icon, one `titleMedium` line saying what is missing, one `bodySmall` line
  saying what to do, and at most one action. Centred in its region.
- **R-STATE-2 Loading:** a skeleton or a small progress indicator in the place of the content; no
  full-screen spinner when part of the screen is usable. Text such as "Loading..." is a fallback.
- **R-STATE-3 Error:** a banner above the affected content with what failed and a retry or next step;
  the failing item (a tool card) stays open. Never only a toast.

## Components

### Buttons
- **R-BTN-1** Four emphases: primary (filled `primary`), tonal (`primaryContainer`), text, and
  destructive (`error`). One primary per view. Radius `shape.medium`.
- **R-BTN-2** Text is `labelLarge`. Order in a row: the primary last. A destructive action is never
  the default and asks for confirmation unless it is undoable.

### Inputs
- **R-INPUT-1** One text field style: outlined, `shape.small`, `bodyMedium`, label above or inside.
  Errors show under the field in the `error` role with text.

### Dialogs
- **R-DIALOG-1** Centred modal, `shape.large`, `spacing.lg` padding, a `titleLarge` title, actions
  right-aligned (primary last), scrim per R-ELEV-3. Escape and the scrim close it unless it is destructive.
  The surface is `surfaceContainerLow` with a 1 px `outlineVariant` border; it is at most 400 px wide (the
  default); only a large form (New worktree, Project setup) is 560 px (`size="large"`).

### Lists
- **R-LIST-1** Rows at least 30 px, `bodyMedium` title and optional `bodySmall` second line; selected
  row uses `primaryContainer`; hover and press use the state layers; dividers are `outlineVariant` and
  only between groups. A list that would push the sidebar's tree out of view, as the waiting sessions'
  does, shows three rows, its total and a compact text button for the rest, which also shortens it again.

### Cards
- **R-CARD-1** `surfaceContainerLow` fill, 1 px `outlineVariant` border, `shape.medium`, `spacing.md`
  padding, no shadow. A card has one `titleMedium` heading at most. Cards do not nest. In a grid a card is as tall
  as its content and the next one follows under the shortest column (All sessions). A board's columns share the
  width, down to `BOARD_COLUMN_MIN_WIDTH`, below which the board scrolls sideways; a board card has its actions in
  one menu at its title and its states, refusals and errors on the card.

### Tables
- **R-TABLE-1** `AppTable`: a muted `caption` header, rows divided by a 1 px `outlineVariant` line, columns that
  share the width. Under `BREAKPOINT` of its own width (the Workers table: `WORKERS_TABLE_MIN_WIDTH`, 800) the rows
  stack, a value that would not say what it is (a time) is named, and an empty one is left out. A control that opens a
  row takes its cell's width, `LIST_ROW_MIN_HEIGHT` high, `TOUCH_TARGET` when stacked.

### Menus
- **R-MENU-1** `shape.medium`, level 2 shadow, `bodyMedium` items at least 36 px, icons 20, a divider
  only between groups. Opening a menu does not shift the layout. The surface is that of a dialog; the chosen
  option has the `primaryContainer` fill, and a dropdown field, or a menu that shows an item's choices, also marks it
  with a check.

### Chips
- **R-CHIP-1** `shape.small`, `labelMedium`, `surfaceContainer` fill. Model, Mode, Effort and Attach
  are the same chip (`AppChip`). A selected chip uses `primaryContainer`. Chips never wrap a single label. A chip may show less
  than its name ("Default" for "Model: Default"); its tooltip and accessible name say the whole.

### Banners
- **R-BANNER-1** Full width of the region, `shape.medium`, status container fill with its text role,
  an icon, one message line, at most one action. Errors use `role=alert`; others a polite live region.

### Toolbars
- **R-TOOL-1** Slim: one 48 px top bar holds a screen's title, state, views or filters, details and menu;
  48 px icon targets, `spacing.sm` gaps (none on a phone, whose targets carry their own padding, and
  whose needs-you count is 40 px wide), a `titleMedium` title. Actions are text or icon buttons, never
  primary-filled. It stays one line: what it gives up is decided from measured widths, and the needs-you
  count and the details control are never given up.

### Composer
- **R-COMP-1** One box at the foot of the session's pane and as wide as it, with nothing below: `surfaceContainerLow`, 1 px
  `outlineVariant` (`primary` while the field has the focus), `shape.large`. The box is the field's outline (R-INPUT-1). Under the field one row of
  controls, the same at every width (#3521): Attach and Commands as icon buttons, then the indicator, a chip naming the
  model, a permission mode that is not Default and the plan's usage, then Stop while a turn runs (its word from
  `COMPOSER_ROW_MIN` of the box's own width, else its icon) and Send. The indicator's menu has the model, effort and
  mode, the large editor and the usage figures. No other control sits at the input.
  Send is the one primary, and round: the one exception to R-SHAPE-1 and R-BTN-1. What
  the composer has to say is above the box.

### Transcript cards
- **R-TCARD-1** Tool cards are folded by default and show a one-line summary (`bodySmall`, mono for
  commands); a failing card opens itself. Same card rules as R-CARD-1. Message text uses `bodyLarge`.
  The conversation spans its pane: tables, code blocks and tool cards take its width, a wider one
  scrolls on its own, and prose (paragraphs, lists, headings, quotes) is at most `COLUMN_WIDTH` (720),
  start-aligned.

## Coordinator desk

The main screen (#2989) has the one persistent right column of the app. Its widths are in `src/theme/layout.ts`.

- **Layouts.** Phone: below `BREAKPOINT` (600), one column. Compact: a pane under `DESK_SIDE_MIN_PANE` (800), tabs
  without the right column. Full: the right column, `DESK_SIDE_WIDTH` (340) wide until resized. The pane, not the window, decides
  between the last two, so the drawer's width counts. The drawer never leaves the pane less than `DESK_MIN_PANE` (360).
- **The right column** is flat: a 1 px `outlineVariant` line divides it, no shadow and no tone of its own. It is one
  focusable region that scrolls alone; its sections are a `heading` with an optional count badge, then cards or rows.
  A control in the top bar hides and shows it, remembered in the browser; the board and the Workers view, which
  fill the pane, start without it and share a choice of their own. Hidden, the full layout serves what it held as compact does: the needs-you count and the menu's views.
- **What the column holds** depends on what the centre shows (#3524). On a coordinator (Chat, Board, Workers): only
  what needs the user, and "Nothing is waiting for you." otherwise. On a worker: its steps and its recent actions,
  and the top bar counts what waits. Without a column, one row over the worker's session opens both as a view.
- **Its width** is the user's: the column's start edge drags it, and Left and Right step it, between
  `DESK_SIDE_MIN_WIDTH` (280) and `DESK_SIDE_MAX_WIDTH` (720), never leaving the chat less than `DESK_MIN_PANE`.
  It is remembered in the browser. Enter or a double click on the edge, or the menu's reset, goes back to 340.
- **The item area** of phone and compact holds the first thing that needs the user. It scrolls inside, takes at most
  35 % of the window's height, and gives height up before the chat does (`DESK_CHAT_HEIGHT`), so that the composer is
  always whole in view. Its position mark is outside the scrolled part.
- **The status** (connection, daemons, plan usage) is one line at the foot of the sidebar (the coordinator list, and
  All sessions' tree), never a bar under the page:
  `caption`, the state in words, one plan percentage. A press opens a popover with the connection, the daemons and
  each plan reading once. The collapsed rail has one icon for it above the expand control, which opens the same
  popover.
- **The phone's menu button** has a small mark, without a number, while the menu shows a count on another coordinator's row
  or on "All sessions". The selected coordinator's own count does not set it. In the sidebar of All sessions and of a
  session, "Coordinators" counts what waits for the user on all of them, and the button has the mark for it.
- **What has no column or tab** in a layout is a view from the overflow menu, named in the address, with a text
  button back to the chat.

## Font

The UI font is **Inter**, bundled through `@expo-google-fonts/inter` (static weights 400, 500 and 600;
about 300 KB per file). Licence: SIL Open Font License 1.1, which allows bundling and redistribution.
It is never loaded from a CDN. Code stays Fira Mono. The fallback is the system UI font
(`system-ui`, `-apple-system`, `Segoe UI`, `sans-serif`) while the bundle loads or if it fails.

## Primitives kit

Screens build from the kit in `apps/client/src/ui/` (barrel `src/ui/index.ts`), not from Paper's components
(the lint below guards the import). Every primitive reads colours from `useTheme()` and sizes, radii and spacing from the
tokens, takes no colour, radius or font override, and passes `testID` and accessibility props through. Strings come
from the caller (i18n). `tests/ui/kit.test.tsx` renders every variant in light and dark and doubles as the gallery.

| Primitive | Use | Rules |
|---|---|---|
| `AppText` | all text; `role` (`title`, `heading`, `body`, `bodyStrong`, `label`, `caption`, `code`, `bodyLarge` for message text, `labelMedium`, `labelSmall`) and `tone` (`default`, `muted`, `danger`, `accent`; `onAccent`, `onSelected`, `onSecondary`, `onError` for text on the accent, a selected row, a picked segment, an error strip); `level` sets a heading's level, `live` announces a change | R-TYPE-1..4 |
| `AppSpan` | a run inside an `AppText`: `bold`, `italic`, `strike`, `code` or a `link`; keeps the size and colour around it | R-TYPE-3 |
| `AppButton` | `emphasis` `primary` / `tonal` / `text` (default) / `destructive`; `compact` for the sidebar; `selected` for chip use; `loading`, `disabled` | R-BTN-1/2, R-DENS-1 |
| `AppTextField` | the one outlined field; `error` shows as text under it, replacing `helper`; `placeholder` (in place of the floating label), a `trailing` icon button and `dense` for the sidebar filter; `bare` (no outline, fill or label) inside a surface that draws the edge, such as the composer | R-INPUT-1 |
| `AppCard` | flat surface; `padding` `none`/`sm`/`md`/`lg`, `gap`, `fill`, `shrink`; `status` `error`/`warning` colours the edge of a failed or waiting item; `raised` only for floating things (menus) | R-CARD-1, R-ELEV-1/2 |
| `SwitchRow` | a setting that is on or off: label, caption and Paper's switch; `muted` for a detail of a card; the caption is read with the switch's name | R-DENS-1, R-TYPE-2 |
| `AppChip` | the one chip: a choice, an action or (with `onClose`) a removable item; a short `label` beside its whole `accessibilityLabel`, which is its tooltip; `expanded` for a chip that opens something; `icon`; `role` `link` for one that goes elsewhere, `text` for one that only says something; 30 px, 40 px on a phone | R-CHIP-1, R-DENS-1 |
| `AppPill` | a state in one word, with an optional icon; `tone` `neutral`/`success`/`warning`/`error` | R-SHAPE-1, R-COLOR-2/4 |
| `AppListRow` | title, optional second line, `level` 0-3 for tree depth (indent and guide stay put when the title truncates), `selected` | R-LIST-1, R-DENS-2 |
| `StateMark` | a glyph and a word in a state tone (`success`, `attention`, `error`, `muted`); pulses only on request and never with reduced motion | R-COLOR-3, R-MOTION-3 |
| `EmptyState` | what is so, one line on what it means, at most one action | R-STATE-1 |
| `AppLoading` | a small indicator beside what is waited for, in the place of the content; a named progress bar in a polite live region, a still mark with reduced motion | R-STATE-2, R-MOTION-3 |
| `ReadNote` | what stands where a read's data will be: `AppLoading`, then an error `AppBanner` when it failed, nothing once there is a value; `onRetry` adds the retry where showing the place again does not ask again; it writes its own texts around the `name` it is given | R-STATE-2/3, R-BANNER-1 |
| `AppBanner` | `tone` `info`/`warning`/`error`/`success`, one message, at most one action; error is `role=alert`, others a polite live region | R-BANNER-1, R-STATE-3 |
| `AppDialog` | centred modal, `shape.large`, `spacing.lg`, `titleLarge`, `size` `small`/`large`/`wide` (900 px, for long text); `AppDialogScroll` is its scrolling part; Escape and scrim close it unless `busy` | R-DIALOG-1 |
| `AppTable` | a header row and rows of cells that share the width; stacked rows where narrow; a column with `sort` has a button in its head, with `aria-sort` on it | R-TABLE-1, R-CHIP-1 |
| `ShareBar` | how large a part is, beside its number: `outline` on `surfaceContainer`, `spacing.xs` high, `shape.full`; `share` 0 to 1, clamped; decorative (`aria-hidden`) | R-COLOR-1/2/4 |
| `AppTabs`, `AppTabPanel` | a row of tabs, the selected one `bodyStrong` over a 2 px `primary` line, and the panel each shows; the row is one tab stop, arrows move the focus and Enter or Space opens; a panel not shown stays mounted | R-DENS-1, R-COLOR-1/4 |
| `SettingOrigin` | under a setting's value: where it comes from, and the way from an override to its default | R-TYPE-2 |
| `PopoverLink` | a link in an `AppPopover`'s panel, which closes the panel | R-MENU-1 |
| `AppPopover` | free content in a panel beside its anchor, a labelled dialog; Escape or an outside press closes it and returns the keyboard to the anchor | R-MENU-1 |
| `OverflowMenu`, `SelectField` | the two menus: actions behind a button, and a labelled dropdown field; both draw `AppMenu` | R-MENU-1 |

Usage rules not enforced by code: one `primary` button per view or dialog; `destructive` only in a dialog action
row or a confirmation; the primary action comes last in a row; cards do not nest.

## Guards (CI)

`pnpm --filter @micold/client lint` fails on a raw value in `apps/client/src` and `apps/client/app`
(`apps/client/eslint-rules/design-tokens.js`; the scales are read from `tokens.generated.ts`):

| Rule | Fails on | Fix |
|---|---|---|
| `design-tokens/no-raw-radius` | a `borderRadius` or corner radius that is not 0 or a `shape` value | `shape.*` |
| `design-tokens/no-raw-spacing` | `padding*`, `margin*`, `gap`, `inset` and friends with a value that is not 0 or on the spacing scale | `spacing.*` |
| `design-tokens/no-raw-type` | a literal `fontSize`, `lineHeight`, `letterSpacing`, `fontWeight`, `fontFamily` | an `AppText` role |
| `no-restricted-imports` | Paper's `Button`, `TextInput`, `Dialog`, `Menu`, `Searchbar`, `Text`, `Surface`, `Card` | the kit in `src/ui` |
| `no-restricted-syntax` | a colour literal, physical `left`/`right` | a theme colour, `start`/`end` |

The token layer (`src/theme/`), the kit (`src/ui/`, which wraps Paper and maps type roles) and
`src/platform/fonts.ts` are exempt where they must name the value.

**No baseline.** The guards are strict: there is no suppression file, and `apps/client/tests/lint/designTokens.test.ts`
fails when `apps/client/eslint-suppressions.json` comes back. Never add one, with `--suppress-all` or by hand, to
make a failure go away: fix the code. `apps/client/tests/lint/kitOnly.test.ts` also fails on an import of a
banned Paper component outside `src/ui/`, so an `eslint-disable` comment does not get one through.

**Screenshots are never committed.** `scripts/ci/no-new-images.sh` (run by CI on a pull request,
`scripts/tests/no-new-images.test.sh`) fails a diff that adds an image under `apps/`, `specs/`, `docs/` or
`crates/`. Put before/after screenshots in the PR body.

**Visual regression.** `mise run client-visual` runs `apps/client/e2e/visual/visual.spec.ts` in Chromium: the
screens of `e2e/visual/screens.ts` in light and dark at 1280 and 390 px, pixel-compared with baselines in the
git-ignored `apps/client/e2e/visual-baseline/`. Capture the baseline from the merge base first
(`playwright test -c playwright.visual.config.ts --update-snapshots` there), then run it on your change; an
intended look change is a diff you review and report in the PR. `e2e/geometry.spec.ts` (the default Playwright
config, all three engines) asserts layout facts instead of pixels. Add a screen to `screens.ts` when an area
adds one.

## Changing the rules

Change the Rust tokens, regenerate the TypeScript, update this page, and say so in the PR; show
before/after screenshots (wide and narrow, light and dark) for every visual change. The `ui-design`
skill applies these rules when a change is planned; the `ui-review` skill checks a diff against them.
