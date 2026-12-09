# Autopilot ledger — #2310 new-session-from-worktree

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2310 (jaro: "I also can't add new session to existing worktree"; design A + B approved at https://claude.ai/artifact/36ZqzAz415y6J1Cqm3uMS7). labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #2310
- **Worktree branch**: claude/project-thread-bn8a5w
- **Started**: 2026-12-09
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2316 | design (spec, plan, tasks) | merged | 86434b8 |
| #2321 | M1 row action and Details step | merged | 219bd80 |
| #2324 | M2 redesigned picker | open at f2b9737, CI running | - |
| close (branch close-2310, not pushed in cloud) | close the spec | not yet opened | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| Spec 2310 | 1 | spec | spec.md | none (ships in design PR) | reviewed (round 3 CLEAN) |
| Plan 2310 | 2 milestones | plan | plan.md, research.md, data-model.md, quickstart.md, contracts/ | none (ships in design PR) | reviewed (round 2 CLEAN) |
| Tasks 2310 | T001-T031 | tasks | tasks.md | none (ships in design PR) | merged in #2316, round 2 CLEAN |
| M1 | T001–T020 | full | Row action and Details step (US1, US2) | - | merged in #2321 (219bd80) |
| M2 | T021–T031 | full | Redesigned worktree picker (US3) | - | PR #2324 open, reviews A and B round 2 CLEAN |

## Decisions

- Clarify round 1 (2026-12-09): taxonomy scan of spec.md found no critical ambiguity; 0 questions, nothing escalated, spec.md unchanged.
| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec 2310 | 1 | spec | 522ca734f5028e7e12e4d3509dd9d148a36f45a3 | 1a8265f122f5d8273afc9894be8a13932a0d0c85:9638fc15af94a73bab23afc6cceac19383f69866 | CHANGES: F1-F5 fixed |
| Spec 2310 | 2 | spec | 522ca734f5028e7e12e4d3509dd9d148a36f45a3 | a9742f4ff41e4b89f68b96a54d16048c3285d5b5:522ca734f5028e7e12e4d3509dd9d148a36f45a3 | CHANGES: F1 fixed, F2-F4 fixed |
| Spec 2310 | 3 | spec | 19bfee51d56475b1f74ebc5491020063be27abe1 | 0d5ffc58a94cbd4c7fcc1ae90e4969bc6ccb3047:14f163cad59617d89fd065c15bc96f2d224800e5 | CLEAN (3 minor wording fixes applied) |
| Plan 2310 | 1 | plan | 3d744d8854cc96081dcb2f2f67e1f791c5933a46 | 83963d517ed47ef627fbc54cf2c450cb413d9d84:3d744d8854cc96081dcb2f2f67e1f791c5933a46 | CHANGES: F1-F5 fixed (F1 New session first in row; F2 settings.tsx host) |
| Plan 2310 | 2 | plan | b3e478916e22f8267dcaa15b8abe641c27c506b0 | c253399fff4b657926302730cbbba8526c2a2de9:b3e478916e22f8267dcaa15b8abe641c27c506b0 | CLEAN (1 minor: duplicate ledger rows, fixed) |
| Tasks 2310 | 1 | tasks | 06ec7787b9105540e4637fb5f023c4f30ace24b4 | 0d38e9f542d8e167dae24e56ff55e5ca696b7809:06ec7787b9105540e4637fb5f023c4f30ace24b4 | CHANGES: F1 (unavailable key moved to M2/T028; plan, contract, tasks agree) and F2-F4 fixed |
| Tasks 2310 | 2 | tasks | 7d35b19f681cafd531f40667511b1ff50c4acd1f | 3c64b5ab8f5c29ce46e404be380865dddc57dc6f:7d35b19f681cafd531f40667511b1ff50c4acd1f | CLEAN (1 minor: ledger blank line, fixed) |
| M1 diff (A, code-review high) | 1 | 0a91339..76385ea | 76385eabdf23bb1db11de02aed8abf001aff8d7a | 5ae7c204aa0b43ee8f1386b73dc063b67d991801:76385eabdf23bb1db11de02aed8abf001aff8d7a | CHANGES: A-F1, F2 (template state), F3 (maxHeight), F4 (bypass), F5 hook extracted (ChoiceGroup merge declined) fixed |
| M1 diff (B, conformance, sonnet) | 1 | 0a91339..76385ea | 76385eabdf23bb1db11de02aed8abf001aff8d7a | 5ae7c204aa0b43ee8f1386b73dc063b67d991801:76385eabdf23bb1db11de02aed8abf001aff8d7a | CHANGES: B-F1 (tdd/cycle-log.md written from a real red run), F2 (imports merged), F3 (jest cases added) fixed |
| M1 diff (A, code-review high) | 2 | M1 | e07af5a2cbe116593ae0ef0e799fb4cfaf1f3672 | 9536de84b37e495f761d90b7cb0a211d56cc67c8:deb2ca7da09489a6cd129d69c8bfdd6924d28c9a | CLEAN: F1 (height floor 120) fixed, F2 (red-summary.txt committed, mix stated) fixed |
| M1 diff (B, conformance, sonnet) | 2 | M1 | e07af5a2cbe116593ae0ef0e799fb4cfaf1f3672 | 9536de84b37e495f761d90b7cb0a211d56cc67c8:deb2ca7da09489a6cd129d69c8bfdd6924d28c9a | CHANGES: F1 (drift-M1 records four files, fixed, prose only; OverflowMenu refactor kept for the duplication rule), F2 (useMenuOverlay.test.tsx), F3 (cycle-log reconciled) fixed; no round 3 (MAJOR fix prose only) |
| M2 diff (A, code-review high) | 1 | M2 | 32816c78b0971866cb450571203da3de676c4e06 | 3dab0805832968605b185418934ae1c91aedaee2:32816c78b0971866cb450571203da3de676c4e06 | CHANGES: F1 (project in row name and Recent row), F3, F4, F5, F6, F7, F8 (Recent fallback, link names project), F9 fixed; F2 declined |
| M2 diff (B, conformance, sonnet) | 1 | M2 | 32816c78b0971866cb450571203da3de676c4e06 | 3dab0805832968605b185418934ae1c91aedaee2:32816c78b0971866cb450571203da3de676c4e06 | CHANGES: F1 (drift-M2.md written), F2 (red exception names behaviours), F3 (dialogs.spec comment), F4 (drift records keys) fixed |
| M2 diff (A, code-review high) | 2 | M2 | 138f55fca02c5b9ffaa47c921ada81ac5e8b432e | 32816c78b0971866cb450571203da3de676c4e06:138f55fca02c5b9ffaa47c921ada81ac5e8b432e | CLEAN (2 minors fixed after: no-usable text by link, reveal skips non-scrolling and page ancestors) |
| M2 diff (B, conformance, sonnet) | 2 | M2 | 138f55fca02c5b9ffaa47c921ada81ac5e8b432e | 32816c78b0971866cb450571203da3de676c4e06:138f55fca02c5b9ffaa47c921ada81ac5e8b432e | CLEAN (2 minors fixed after: no-usable text by link, reveal skips non-scrolling and page ancestors) |
| Close diff | 1 | f2b9737..27af925 | 27af92581acf40dd9f4485e042047a34892f9d6c | 7ae1f90817a4cb7ccaa9204ce9db52faa1ce13ac:27af92581acf40dd9f4485e042047a34892f9d6c | CHANGES: F1 criteria 33→23, F2 behaviors 13, F3 eight test files, F4 PR body attribution — all fixed (prose only, no re-review per review-rounds exception) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | A round 1 | F5 (part): extend `ChoiceGroup` instead of `SegmentedChoice` | ChoiceGroup is a wrapping row of chips with no roving tab stop or arrow keys, used by Settings (language, theme); folding the segmented row (joined segments, tab stop, RTL arrows) into it changes both looks and both test suites for no user gain. The Menu open / push / refocus duplication was extracted (`useMenuOverlay`, used by ChoiceChip, OverflowMenu, SelectField), which is the part that carried the bug. |
| M2 | A round 1 | F2: Recent may show an unpickable row while another is checked | Spec FR-006 puts the selected (else open) worktree in Recent whatever its usability, and the checked row stays visible in its group; accepted as specified. |

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

None. <or, one question:>

```
- **Category**: <number and name from rules/escalation.md>
- **Question**: <one sentence>
- **Options**:
  1. <label> (Recommended) — <description>
  2. <label> — <description>
- **Recommended**: <label> — <reason>
- **Evidence**: <paths, commands, results>
- **Banner**: sent <date>
```

<A batch: `### Q1`, `### Q2`... each holding Question, Options, Recommended and Evidence; Category and
Banner stay above them. `scripts/autopilot/run-status.sh` reads these fields.>

## Follow-ups not done

- M1 has 20 tasks (rule 3 threshold ~10): kept whole as the plan decided, because the row action and the Details step share the new dialog shell and neither half is observable alone with the old dialog; M1 diff is mostly tests and spec updates.
- Cloud run: speckit-analyze (forked skill) not run in this unit; consistency checked by hand against spec FRs. Local gate: specs-only only; full gate left to CI.

- Cloud close: `e2e/stack/*` (projects, terminal, structured, structured-default) were edited for the Next step and the agent row but never run (they need the daemon); CI's `client-e2e-stack` job is their only run. Watch it on #2324 and the close PR.
- e2e coverage: the feature is covered by the Playwright mock-e2e specs (`new-session-row.spec.ts`, `new-session-picker.spec.ts`, plus the adapted `dialogs`, `worktree-session`, `phone` specs; chromium run green in the close unit, 44 passed) and by jest. The real-stack e2e covers only the adapted existing flows (Details header names the worktree, Start). The kind e2e (`scripts/e2e-kind.sh`, `micold-e2e` Rust suites) is a cluster deploy suite and does not exercise the web client, so this feature is not covered by kind e2e and needs none.
- Test-first for M1 and M2 is LIKELY, not PROVEN (one feature commit each; M1's red reconstructed): tdd/verification.md F2.
- Firefox and webkit Playwright projects not run in the cloud; CI runs them.
- Spec `**Status**` set to Closed in the close PR; the close PR number goes in *Pull requests* when the orchestrator opens it.
- `mise run gate` not run (no mise in cloud): specs-only close diff, `scripts/check-criteria-observables.sh` run instead.
