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
## M5.8 overview, desk, All sessions, board

- Unit of T064-T066, tier full, branch task-5b423732, no PR yet. State: `running`. Gates: client lint, typecheck, Jest (8 shards),
  Chromium e2e, `ui-review`, doc-set check. Excluded: the Rust gate (no Rust in the diff), Firefox and WebKit (left to CI).
- T064-T066 done. `speckit-tdd-run`: no `tdd/` list for 2381, so red was taken from `tests/features/coordination/restyle.test.tsx`
  (4 of 4 failed on the old look) before the change.

### Handover notes (resume after restarts)

Task: micold runtime worker, phase implement. Brief: restyle desk, All sessions, board on the kit (#2381 M5.8); no layout
or behaviour change; never merge; before report_done update #2381, Tokens comment, file follow-ups.

Done:
- e396109a5 restyle + tests; f9f135b12 merged origin/main (incl. M5.7 #3070).
- tsc and `eslint .` clean on f9f135b12.
- Jest: shards 1-4 of 8 passed (448, 342, 324, 358 tests); 5-8 not confirmed (session restarted).

Left:
- Jest shards 5-8, from the worktree root:
  `NODE_OPTIONS=--max-old-space-size=900 apps/client/node_modules/.bin/jest --config apps/client/jest.config.js -i --shard=N/8`
- Fresh-context diff review + ui-review (no subagents alongside heavy steps).
- Before/after screenshots (wide/narrow, light/dark) if memory allows (/tmp scratch is lost on restart), else say so in the PR.
- Push, PR titled "(#2381)", `Refs #2381`, label `visual-update`; `report_pr`; then handoff.

Memory: one heavy step at a time; no export/playwright alongside eslint/jest; commit early.

### Follow-ups (not filed)

- Desk: the count badges are Paper's `Badge`. Its error fill makes a waiting count read as an error (R-COLOR-2); the kit needs a badge.
- Desk: the header's tabs are Paper's `SegmentedButtons`. Its radius is off the shape scale; restyle it or move it to the kit.
- Settings: `ProjectKanbanGroup` still imports Paper's components. It is shown in Settings, so it was outside this unit.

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

### M5.9 result

Dialogs and menus moved to the kit; T067 and T070 done. T068 and T069 stay open: `AppDialog` keeps its `style` prop and
`LargeEditor` (composer's file) still uses Paper's `Dialog`, pending a coordinator answer. Gates run here: lint,
typecheck, Jest (8 shards), Chromium e2e (two specs fail on main's source too: the 100 ms indicator limit and the
terminal URL), dialog screenshots before and after. Firefox, WebKit and the Rust gate are left to CI.

## M5.6 settings

- Unit of T056-T059, tier full, branch task-c56538d3, no PR yet. State: `running`. Part 1 was cut off by a restart (WIP commit
  095587ba9, unverified); part 2 continues it. Gates: client lint, typecheck, Jest, Chromium e2e with layout-parity,
  `ui-review`, doc-set check. Excluded: the Rust gate (no Rust in the diff), Firefox and WebKit (not installed here, left to CI).
- User decisions: 1B (full-width section cards, groups in columns, short sections side by side, index as tabs at every
  width, no 960 px limit); `ChoiceGroup` selected uses `primaryContainer`; headings per R-CARD-1, groups are blocks with a
  top divider and a `titleSmall` heading.
- Part 3 (progress): lint and typecheck of the WIP are clean, no suppression left for this area. Scratch: `/tmp/m56` (logs, before/after
  screenshots). Left: Jest, Chromium e2e, screenshots, `ui-review`, review A and B, docs (T059), ticks, PR.
