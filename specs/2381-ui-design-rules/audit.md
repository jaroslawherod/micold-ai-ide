# UI audit (#2381, M0)

Status: **counts done, screenshots pending.** The sandbox that produced this audit cannot start a
browser (Chromium and Firefox in the Playwright cache fail on missing system libraries: `libglib-2.0`,
`libnss3`, `libgbm` and others), so no image exists yet. Everything below that is a number is
reproducible from the repo; every visual judgment is left to the user.

## Reproduce

```sh
bash specs/2381-ui-design-rules/audit/count.sh          # the counts; output kept in audit/counts.txt
pnpm install && pnpm --filter @micold/client web:export:mock
node specs/2381-ui-design-rules/audit/capture.mjs       # screenshots into audit/*.png (needs a working browser)
```

`capture.mjs` serves `apps/client/dist-mock` and drives the existing mock (the same hooks the e2e specs use) through
25 screen states, each at 1280 and 390 px wide in light and dark (100 images): sign-in, overview, overview with no daemon
online, the drawer, a session with a seeded tool run, tool edge cases, a long transcript, the offline banner, the
session menu, the composer menu, Changes (worktree with a diff, project root), six dialogs, six Settings sections and the
quick switcher.

## Counts (apps/client/src, production code, 184 files)

| Area | Today | Notes |
|---|---|---|
| Raw `borderRadius` numbers | 18 (4: 6, 8: 6, 12: 3, 16: 2, 20: 1) | next to 11 from `shape.*`; hot files: `OverviewCard`, `NavigationRail`, `LineComments` |
| Raw padding/margin/gap numbers | 8 (2: 4, 8: 2, 6: 1, 48: 1) | next to 305 `spacing.*` uses (sm 132, xs 118, md 43, lg 12) |
| Hex or `rgba()` colors | 0 hex, 1 `rgba(` (inside `buildTheme.ts`) | the color layer is clean |
| `fontSize` literals | 0 | |
| `fontWeight` / `fontFamily` literals | 3 / 17 | mono family is chosen per file (`MONO`, `monoFamily`, `"FiraMono_400Regular"`, `"monospace"`) |
| Typography roles | `bodySmall` 189, `labelSmall` 60, `bodyMedium` 59, `labelMedium` 23, `titleSmall` 18, `labelLarge` 15, `titleMedium` 7, `bodyLarge` 5, `titleLarge` 3 | 367 of 377 `<Text>` set a variant; 250 of 367 (68%) are `bodySmall` or `labelSmall` |
| `<Button` | 132 | modes: none (Paper default, `text`) 81, `text` 23, `outlined` 13, `contained` 11, `contained-tonal` 4 |
| `<TextInput` / `<Dialog` | 44 / 43 (includes `Dialog.Title` etc.) | |
| Other Paper components | `Menu` 6, `SegmentedButtons` 4, `Switch` 5, `Surface` 3, `Chip` 3, `Card` 2, `Tooltip` 5 | |
| Custom components in `src/components/` | 42 | |
| Files importing `react-native-paper` | 105 | every feature screen uses Paper directly |
| Icon sizes | 16, 18, 20, 24 | four sizes in 6 uses |

Reading of the numbers (facts, not the user's opinion):

- The issue's color and radius worry is smaller than assumed: no raw colors or font sizes, 18 radii and 8 spacings outside the scale.
- The measurable inconsistency is **role use and component use**: 68% of text is two small steps; 81 of 132 buttons set no
  emphasis, so most buttons are Paper's default text button; mono font is chosen five different ways.
- 105 files call Paper directly, so a rule cannot be enforced until the primitives (M3) exist.

## Candidates for "ugliest screens"

Only candidates; the user decides (open question 1). Chosen by code signals, not by sight, because no image could be rendered:

1. **Overview cards** (`OverviewCard.tsx`): three of the 18 raw radii, a ring/overlay drawn by hand.
2. **Navigation rail** (`NavigationRail.tsx`): raw radius 16 on a 56 x 32 indicator, its own width constants.
3. **Transcript and tool cards** (`ToolCard.tsx`, `PermissionCard.tsx`, `TranscriptView.tsx`): five type roles per file, own mono family.
4. **Changes and diff view** (`ChangesView.tsx`, `DiffView.tsx`, `LineComments.tsx`): five roles, raw radius and spacing in `LineComments`.
5. **Settings** (`EnrollmentTokens.tsx`, `Users.tsx`, `StartupScript.tsx`, `OrchestratorUpstreams.tsx`): five roles, raw spacing, many Paper inputs.
6. **Sidebar and session list** (`Sidebar.tsx`, `TreeView.tsx`): five roles in ten text uses; `TreeView` has a raw radius and 40 px row.
7. **Project setup dialog** (`ProjectSetupDialog.tsx`): raw radius, one of 43 `Dialog` uses.

## Open questions this audit informs

Answers are the user's. The mockups in `mockups/` give three concrete ways to answer 2 to 5.
