# Autopilot ledger: 2381 UI design rules

- **Kind**: feature
- **Supervised**: yes
- **Issue**: #2381
- **Phase**: tasks
- **Next step**: design PR merge, then milestone M2
- **Previous PR**: #2603 (M0 audit + M1 mockups), merged 18a4f0001d0f27f3331ecdc1627bc093fad72287

## Goals as stated by the user
(1) UI clear to read; (2) written rules; (3) UI changes must not silently break how screens look: M4 Guards include
Playwright screenshot baselines of key screens (light/dark, wide/narrow, in CI) besides lint for raw values; reuse the
`audit/capture.mjs` screen list. Main-screen findings (sidebar tree, composer, Settings width) are in `audit.md`.

## Decisions
Theme A chosen by the user. Layout chosen by the user: L1 Focus with theme A (recorded on the issue). L2 Workbench and L3 Command-first are not chosen (`mockups/`).
The chosen layout plus theme A will be implemented: M5 restructures the main screen layout (sidebar tree, regions, composer
row, settings width), not only restyling; no functional change. PNGs stay git-ignored and uncommitted.

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 (opus) | spec.md | 7f26c403427bf565b21f0a849a98bb79f107c50c | 4c202506440071bce2aa083ce7720f5d623460ca:7f26c403427bf565b21f0a849a98bb79f107c50c | CHANGES: 4 MAJOR, all fixed |
| Spec | 2 (sonnet) | fix diff | see commit | same snapshot diff | CLEAN (1 MINOR, fixed prose only) |
| Spec | 2 | spec.md | e52e5a0ccfdab4a7a4be03043726778339a2e7a5 | 4c202506440071bce2aa083ce7720f5d623460ca:7f26c403427bf565b21f0a849a98bb79f107c50c | CLEAN |
| Plan | 1 (opus) | plan artifacts | 773f39e7eae6ce604d1607baca5e7fda6ed06d66 | 7d426dca56beacc301e64d8c992b0cb53a3b2677:773f39e7eae6ce604d1607baca5e7fda6ed06d66 | CHANGES: 2 MAJOR, 3 MINOR, all fixed |
| Plan | 2 (sonnet) | fix diff | 5880d182ddffcd05ce8b82a1729bfcabcd8fc4b2 | 6fd79213cee51b85a24698d23e933d1ae5d79493:5880d182ddffcd05ce8b82a1729bfcabcd8fc4b2 | CHANGES: 1 MAJOR (ui-capture order), fixed |
| Plan | 3 (sonnet) | fix diff | 25d9fe957f291ee18e38c2a0861c6ef89d88264f | 4747b28cfa4f226e0ccd433cbd796e0596507085:25d9fe957f291ee18e38c2a0861c6ef89d88264f | CLEAN (1 MINOR, left) |
| Tasks | 1 (opus) | tasks.md | 377e06174dfe3f95a5d63cc31f49ab713912efc9 | 82456bae57850be1005f86f25efa0ec323a1ff60:377e06174dfe3f95a5d63cc31f49ab713912efc9 | CHANGES: 4 MAJOR, all fixed |
| Tasks | 2 (sonnet) | fix diff | see commit | a001304f3166b1b1dfd9680c7ffb5c4be40c9328:88c4a87743a0dc39b36fd0593bef17b4cd5266b1 | CLEAN (1 MINOR, fixed prose only) |
| Tasks | 2 | fix diff | 347a4062437bb70e15a73dbdc3b875d4317a2e2e | a001304f3166b1b1dfd9680c7ffb5c4be40c9328:88c4a87743a0dc39b36fd0593bef17b4cd5266b1 | CLEAN |

## Milestones

| M | Tier | Depends on |
|---|---|---|
| M2 rules doc, tokens, font, skills | full | none |
| M3 primitives kit | full | M2 |
| M4 guards (lint, client-visual) | full | M3 |
| M5.1 sidebar | full | M4 |
| M5.2 shell | full | M5.1 |
| M5.3 transcript | full | M5.2 |
| M5.4 composer | full | M5.3 |
| M5.5 review and changes | full | M5.2 |
| M5.6 settings | full | M5.2 |
| M5.7 setup and onboarding | full | M5.2 |
| M5.8 overview | full | M5.2 |
| M5.9 dialogs and menus | full | M5.1 to M5.8 |
| M6 cleanup | full | M5.* |

Analyze findings (C1 M3 e2e, G1 chip/menu, F1 key list, A1, A2, C2, G2) fixed in tasks.md and contracts/primitives.md; task size note added instead of splitting.

## Open escalation
None.

## Handover
None. Plan unit done (plan.md, research.md, data-model.md, contracts/, quickstart.md). Next: tasks unit.
## Tokens

Append-only, written at each phase end and at the handoff by `scripts/autopilot-tokens.py --ledger`. `unit` rows hold the change since the last rows of that unit; `total` and `model` rows are cumulative. Sum only `unit` rows.

| Phase | Kind | Unit | Model | Effort | Executes | Input | Cache read | Cache write | Output | Cost eq | Wall s | Tool calls | Rebuilds | Review rounds |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| spec | unit | orchestrator | sonnet-5-5 | default | self | 140 | 4089097 | 150951 | 23424 | 828072 | 345731 | 38 | 1 | - |
| spec | unit | Merge M1 PR 2603 (2381) [a04dc6] | sonnet-5-5 | default | unit | 22 | 415313 | 85355 | 3319 | 164842 | 603 | 12 | 1 | - |
| spec | unit | Spec 2381 [a23968] | sonnet-5-5 | default | unit | 30 | 626788 | 61805 | 13116 | 205545 | 163 | 13 | 0 | - |
| spec | unit | M0+M1 audit and mockups 2381 [abb73c] | sonnet-5-5 | default | unit | 70 | 1957421 | 95104 | 38188 | 505632 | 305 | 36 | 0 | - |
| spec | unit | Review spec 2381 [acee08] | opus-5-5 | default | unit | 14 | 213371 | 46737 | 5396 | 106752 | 56 | 10 | 0 | - |
| spec | unit | Review spec 2381 round 2 [ad710f] | sonnet-5-5 | default | unit | 6 | 59090 | 34355 | 1459 | 56154 | 12 | 3 | 0 | - |
| spec | unit | Check audit images and numbers [aea271] | sonnet-5-5 | default | unit | 6 | 60732 | 40620 | 3513 | 74419 | 30 | 9 | 0 | - |
| spec | unit | M0+M1 2381 part 2 PNGs [aeb079] | sonnet-5-5 | default | unit | 168 | 6436112 | 407862 | 61957 | 1463392 | 343751 | 96 | 3 | - |
| spec | total | run | - | - | - | 456 | 13857924 | 922789 | 150372 | 3404808 | 690651 | 217 | 5 | 2 |
| spec | model | model:opus-5-5 | opus-5-5 | - | - | 14 | 213371 | 46737 | 5396 | 106752 | 56 | 10 | 0 | - |
| spec | model | model:sonnet-5-5 | sonnet-5-5 | - | - | 442 | 13644553 | 876052 | 144976 | 3298056 | 690595 | 207 | 5 | - |

## M5.9 dialogs and menus

- Unit of T067-T070, tier full, branch task-0722b2b5, no PR yet. State: `running`. Gates: client lint, typecheck, Jest, Chromium e2e,
  `ui-review`, doc-set check. Excluded: the Rust gate (no Rust in the diff), Firefox and WebKit (left to CI).

### M5.9 handover

Done by part 1: survey, "before" screenshots (60), a working local Chromium, new entries in `e2e/visual/screens.ts`. Done by part 2: T067's tests
(`tests/lint/kitOnly.test.ts`, `e2e/dialogs.spec.ts`, not yet run in a browser) and the kit half of T068: `AppDialog` (surface, title, action row,
`size`), `AppDialogScroll`, `AppMenu`, `floating.ts`, `AppTextField`'s new props, `ConfirmDialog` (`destructive`), `OverflowMenu`, `SelectField`, and
the menu of `ChoiceChip` (only its menu: the chip is T049's). `tests/ui` is green; `kitOnly` stays red for `Dialog` and `Searchbar` until the feature
dialogs move. No task is ticked and no PR is open.

**Next, in order.**
1. Move the 14 feature dialogs that still import Paper's `Dialog` (`kitOnly` lists them; not `LargeEditor`) as *Dialogs* below says: `title` and
   `actions` props, content as direct children (the gap is `AppDialog`'s), `AppDialogScroll` for each `Dialog.ScrollArea`.
2. Pass `destructive` to `ConfirmDialog` in its callers where the action removes something.
3. Lint, typecheck, the whole client Jest, the mock build and e2e (`dialogs.spec.ts` first), "after" screenshots; look at `LargeEditor`,
   `ShortcutSheet` and the quick switcher, which were not edited.
4. T069, T070, then *Before the PR*. Add `Menu` and `Searchbar` to `paperBan` in `eslint.config.js`, with its comment.

**Changed from the design below, because two questions are open** (coordinator, unanswered; do neither): (1) side gutters and a maximum height for
`AppDialog` on phones, (2) removing its `style` prop, which needs edits in `QuickSwitcher`, `ShortcutSheet` and `LargeEditor`. So `style` stays,
`size` is `large` 560 by default (the width those three have today) or `small` 400 (questions, one field), and Setup and `RunFirstDialog` keep their
own `style`. A dialog without `actions` gets no bottom padding from the kit, since the switcher pads its own end. `LargeEditor` is the one exception
in `kitOnly`. SC-004 (no Paper `Dialog` outside the kit) and T068's `style` removal cannot be met until (2) is answered: if only these are left,
return HANDOVER before the PR.

**Tools.** `. /tmp/claude-65532/m59/env.sh` in every Bash call: it sets PATH, the browser libraries, `$S` and enters `apps/client`. `pnpm` is
`corepack pnpm`. Build the mock with `env -u LD_LIBRARY_PATH corepack pnpm web:export:mock` (about 95 s). Capture: copy
`$S/m59-capture.spec.ts` to `e2e/` (never commit it), then `OUT_DIR=$S/after npx playwright test --project=chromium m59-capture` (3 min).
Contact sheet: `cd $S; node sheet.mjs before out.png <name>-<wide|narrow>-<light|dark> ...`. "Before" is in `$S/before`.
Never write `../..` paths in Bash: a hook refuses them.

**Kit design.**
- `AppDialog` (superseded in part, see above): drop `style`; add `size` `default` 400, `large` 560, `wide` 640 (quick switcher), `editor` 900 (large editor), so that the two
  screens of other workers keep their widths with a one-line edit; `ShortcutSheet` gets `size="large"`. Keep Paper's `Dialog` as the shell, with all
  children in one padded `View`: padding `lg`, gap `md`, `flexShrink: 1`, title as `AppText role="title"`, actions as a plain right-aligned
  row with gap `sm` (Paper's `Dialog.Title` and `Dialog.Actions` go). `surfaceContainerLow` fill (the mockup's surface), 1 px `outlineVariant`,
  the level 3 token shadow. Height is at most the window less 2 x `lg`, and on a phone a gutter at each side (today a dialog runs edge
  to edge, and Add daemon runs off the screen with its buttons out of reach). Drop the then doubled `paddingBottom` in the switcher and the sheet.
- A dialog scroll area in the kit: `flexGrow: 0`, `flexShrink: 1`, optional `maxHeight`, `testID`, and an opt-in tab stop
  (`tabIndex={0}` only where it is today: ConfirmDialog, RunFirst, ConfirmationHost, the plan dialog).
- `AppTextField`: add `autoCapitalize`, `autoCorrect`, `keyboardType`, `numberOfLines`, `noteTestID` (to keep `decision-note-hint`, `<id>-problem`,
  `add-daemon-error-*`), and role `alert` on an error note. `autoFocus`, `onKeyPress` and `onSubmitEditing` are on main already.
- `ConfirmDialog`: primary confirm; optional `destructive`. Callers: Users, WorkerPod, ProvisionedDaemons, ProjectKanbanGroup, ProjectRepositories,
  useCoordinatorActions.
- A shared menu look for `OverflowMenu` and `SelectField` (Paper `Menu` `contentStyle` and `Menu.Item`): `shape.medium`, 1 px `outlineVariant`,
  `surfaceContainerLow`, level 2 token shadow, `bodyMedium`, 40 px items, 20 px icons (`leadingIcon` as a function with `AppIcon`). `SelectField` field:
  `shape.small`, `AppText`, a chevron `AppIcon`. `useMenuOverlay` needs no change.

**Dialogs.** Failures: `AppText role="caption" tone="danger" accessibilityRole="alert"`, same testIDs. Cancel is `text`, confirm is `primary`;
`destructive` for End session, Forget, Reject and the delete and stop confirmations of ConfirmationHost. Keep the button order. `size="large"`: New worktree,
Project setup, Add daemon. The picker's `Searchbar` becomes `AppTextField` with placeholder and a clear button (`sidebar.filterClear`). `PickerRow`:
selected fill `primaryContainer`. Decision's PR lines: `AppSpan link`. A dialog renders in a portal outside the providers: pass `t` down.
The composer's `LargeEditor` keeps `Dialog.Title`, `Dialog.Content` and `Dialog.Actions` as children: check that it still looks right.

**Before the PR.** Merge `origin/main` (#3036 touches `AppButton`, `AppText`, `kit.test.tsx`), prune suppressions, docs, `ui-review`, reviews A and B.
Follow-ups seen, not filed: `SegmentedChoice`, `ListingPicker`, `Choice` and `ModelNameDialog`'s siblings are not on the kit's roles.
