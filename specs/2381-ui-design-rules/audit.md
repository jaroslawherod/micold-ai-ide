# UI audit (#2381, M0)

Status: **counts and screenshots done.** Numbers are reproducible from the repo (`audit/count.sh`); the 96 screenshots
were generated into `audit/*.png` by `audit/capture.mjs` (not committed; the script was removed at M6, `apps/client/e2e/visual/screens.ts` replaces it); every visual judgment is left to the user.

## Counts (apps/client/src, production code, 200 files)

| Area | Today | Notes |
|---|---|---|
| Raw `borderRadius` numbers | 17 (4: 5, 8: 6, 12: 3, 16: 2, 20: 1) | next to 13 from `shape.*`; hot files: `OverviewCard`, `NavigationRail`, `LineComments` |
| Raw padding/margin/gap numbers | 8 (2: 4, 8: 2, 6: 1, 48: 1) | next to 322 `spacing.*` uses (sm 137, xs 128, md 44, lg 13) |
| Hex or `rgba()` colors | 0 hex, 1 `rgba(` (inside `buildTheme.ts`) | the color layer is clean |
| `fontSize` literals | 0 | |
| `fontWeight` / `fontFamily` literals | 4 / 17 | mono family is chosen per file (`MONO`, `monoFamily`, `"FiraMono_400Regular"`, `"monospace"`) |
| Typography roles | `bodySmall` 192, `labelSmall` 64, `bodyMedium` 64, `labelMedium` 23, `titleSmall` 18, `labelLarge` 16, `titleMedium` 7, `bodyLarge` 5, `titleLarge` 3 | 378 of 391 `<Text>` set a variant; 256 of 378 (68%) are `bodySmall` or `labelSmall` |
| `<Button` | 132 | modes: none (Paper default, `text`) 81, `text` 23, `outlined` 13, `contained` 11, `contained-tonal` 4 |
| `<TextInput` / `<Dialog` | 44 / 43 (includes `Dialog.Title` etc.) | |
| Other Paper components | `Menu` 6, `SegmentedButtons` 4, `Switch` 5, `Surface` 3, `Chip` 3, `Card` 2, `Tooltip` 5 | |
| Custom components in `src/components/` | 45 | |
| Files importing `react-native-paper` | 113 | every feature screen uses Paper directly |
| Icon sizes | 16, 18, 20, 24 | four sizes in 6 uses |

Reading of the numbers (facts, not the user's opinion):

- The issue's color and radius worry is smaller than assumed: no raw colors or font sizes, 17 radii and 8 spacings outside the scale.
- The measurable inconsistency is **role use and component use**: 68% of text is two small steps; 81 of 132 buttons set no
  emphasis, so most buttons are Paper's default text button; mono font is chosen five different ways.
- 113 files call Paper directly, so a rule cannot be enforced until the primitives (M3) exist.

## Candidates for "ugliest screens"

Only candidates; the user decides (open question 1). Chosen by code signals first; check them against `audit/*.png`:

1. **Overview cards** (`OverviewCard.tsx`): three of the 17 raw radii, a ring/overlay drawn by hand.
2. **Navigation rail** (`NavigationRail.tsx`): raw radius 16 on a 56 x 32 indicator, its own width constants.
3. **Transcript and tool cards** (`ToolCard.tsx`, `PermissionCard.tsx`, `TranscriptView.tsx`): five type roles per file, own mono family.
4. **Changes and diff view** (`ChangesView.tsx`, `DiffView.tsx`, `LineComments.tsx`): five roles, raw radius and spacing in `LineComments`.
5. **Settings** (`EnrollmentTokens.tsx`, `Users.tsx`, `StartupScript.tsx`, `OrchestratorUpstreams.tsx`): five roles, raw spacing, many Paper inputs.
6. **Sidebar and session list** (`Sidebar.tsx`, `TreeView.tsx`): five roles in ten text uses; `TreeView` has a raw radius and 40 px row.
7. **Project setup dialog** (`ProjectSetupDialog.tsx`): raw radius, one of 43 `Dialog` uses.

## User findings

The user's answer to open question 1 (what is ugliest): the main screen is the worst, hard to follow.

- Sidebar: hard to tell a daemon from a project from a worktree; the buttons are too large.
- Composer: unclear. Buttons on the right plus a `+` button whose menu repeats the same options; the newly added model
  button does not match the rest.
- Overall: cluttered; hard to quickly see sections and what each is for.
- Settings: a fixed-width column, not full width. Some sections are very tall while the right side stays empty, as if
  designed for low resolution.

Addressed in all three mockup layouts: an explicit sidebar tree with three visibly different levels (D daemon, P
project, W worktree: key badge, weight, indent and guide line), compact sidebar buttons, one composer control row where
Model, Mode, Effort and Attach are the same chip and there is no `+` menu, labeled sidebar sections, and a full-width
Settings page with sections as a grid of cards.

## Decisions so far

- **Theme A chosen by the user** (warm neutrals, muted green accent, soft radii, relaxed spacing, bundled UI font).
- **Layout still open**: three layouts (L1 Focus, L2 Workbench, L3 Command-first) in `mockups/`. Layout is chosen first,
  theme second.
- The user confirmed the chosen layout plus theme A will be implemented. Scope note for M2 to M5: M5 includes
  **restructuring the main screen layout** (sidebar tree, regions, composer row, Settings width) to the chosen layout,
  not only restyling; no functional change.

## Open questions this audit informs

Answers are the user's. Question 2 to 5 (theme) is answered: theme A. The mockups in `mockups/` now compare three layouts.

## Goals as stated by the user

1. The UI must be clear to read.
2. Set up written rules for it.
3. UI changes must not silently break how screens look. M4 Guards must therefore include visual regression checks
   (Playwright screenshot baselines of the key screens, light and dark, wide and narrow, run in CI) in addition to lint
   for raw values.

Note for M4: the screen list in `audit/capture.mjs` (now `apps/client/e2e/visual/screens.ts`) (24 states, 1280 and 390 px, light and dark) is reusable as that
baseline set. Not a code change in this PR.
