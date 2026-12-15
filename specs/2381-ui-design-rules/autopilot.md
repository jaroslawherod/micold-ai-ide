# Autopilot ledger: 2381 UI design rules

- **Kind**: feature
- **Supervised**: yes
- **Issue**: #2381
- **Phase**: plan
- **Next step**: tasks unit (plan done, reviewed CLEAN in 3 rounds)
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
