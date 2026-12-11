# Autopilot ledger — #2351 composer-session-commands

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: /speckit-autopilot #2351 (labels: bug). Started as the bug flow; switched to feature
  because the daemon's per-session `CommandList` has no wire path to the web client. Earlier bug
  ledger: `specs/quick/2026-12-11-2351-composer-session-commands.autopilot.md` (gitignored).
- **Kind**: feature
- **Supervised**: yes
- **Effort**: default
- **Issue**: #2351
- **Worktree branch**: fix/2351_web-client-typing-in-the-composer-lists-a-fixed
- **Started**: 2026-12-11
- **Phase**: milestone M1
- **Next step**: M1: T016 (protocol compat test), then verify.md (scoped gate + review A high, review B, full gate), PR

## Pull requests

| PR | Kind | Status |
|---|---|---|
| #2366 | design | merged 1d17c659ae697f9b50eb3ff1059fcad1a23dd72f |

## Milestones

| Milestone | Tasks | Tier | Status | PR |
|---|---|---|---|---|
| M1 — session command list on the transcript wire | T001–T016 | full | in progress | — |
| M2 — web `/` menu lists the session's commands (MVP) | T017–T036 | full | pending | — |
| M3 — the menu follows the session's latest list | T037–T048 | full | pending | — |

## Decisions

- Clarify round 1 (2026-12-11): coverage scan found no critical ambiguities; wire shape, transport and history replay are plan-level. No spec change.
- Plan (2026-12-11): list rides on the transcript (`transcript_opened.commands`+`commands_seq`, push `transcript_commands{seq}`), computed in the orchestrator by core `CommandTracker` over latest Init/CommandsReported; no daemon wire bump (research R1-R5).
- Plan review F1 (2026-12-11): `/reload-skills` does not change the list (one CommandsReported per spawn, #943 rule); spec US3 prose example changed to a restart, acceptance scenarios unchanged.
- Tasks (2026-12-11): plan's two milestones cut into three: M1 wire (foundational, observable on `/api/ws`: kept as its own milestone because wire + client together is far over 800 lines), M2 US1+US2 client menu, M3 US3 live list (one milestone per story). M2 keeps 20 tasks: US1's six scenarios share one pipeline (protocol, reducer, rows, palette, composer), no scenario split gives a deliverable alone; US2 is the null branch of the same rows. Plan *Milestones* updated. Polish T049–T050 change no code: close unit. Optional after_tasks hook `speckit.tdd.plan` not run (tests already precede implementation in every phase).
- Analyze (2026-12-11): fixed C1 (M3 stack e2e for reopen; real path per milestone stated in tasks and plan Constitution I), C2 (stand-in CLI note in plan), C3 (US2 unit cases folded into T019, T036 a regression guard, no-op task dropped), C4 (orchestrator tests split T006–T008, long-list scenario T023), I1 (spec Assumptions: "daemon" = server side), I3, U1 (2000 ms), U2, U3, U4. E2 not needed: no path is declared `micold-user-facing`. Tasks renumbered T001–T050.
| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

- M1 (2026-12-11): the `tdd.run` pre-hook stops without `tdd/test-list.md` (not planned, see Tasks decision); tasks.md orders each failing test before its code, and that order was followed with red observed per step (T001 type mismatch on `terminal_only`; T002-T004 `todo!` stubs; T005 commands dropped on round trip and `SessionCommand` missing from the schema; T006-T008 `a list` / no list on open). T008 pushes `CommandsReported` straight into each event stream (two sessions share one cwd, so one stand-in script); T007 relaunches the stand-in with `initialize`.
- M1: `process::tests` (2 tests, `crates/micold-core/src/process.rs`, untouched) fail on this host ("descendant outlived the tree kill"): environmental, so the local full gate may go red there; CI is the judge.

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | design | ad4450cc1066ee28a680514b2689db5b04722220 | 87ead2ace78159c923490f991b584ebde322e21e:03f61a8ce70bd0a9aa2ac7bfa452adb5c3eafa6c | CHANGES: 2 MAJOR, 2 MINOR (all fixed) |
| Review spec | 2 | design | ad4450cc1066ee28a680514b2689db5b04722220 | e7858d932b516b174ded19fa8850dfb77503791a:be5c996c612a2fdcdfbb83666781a078f69aea9b | CLEAN |
| Review plan | 1 | design | 6310cfb07652a9f03fa041d33ffc3b4f20c3c035 | 8e89b36a79b8aef66f28ca9170adc512641e9aec:ec3627ce6bda3f5e6aec7456e750c37f091e2903 | CHANGES: 1 MAJOR, 3 MINOR (all fixed) |
| Review plan | 2 | design | 6310cfb07652a9f03fa041d33ffc3b4f20c3c035 | 6be8ae345c17cf6a60048dc813b21cd11d326577:0baf848901a5c0399ae2f1bf4a35faa8feff8d95 | CLEAN (1 MINOR fixed, prose only) |
| Review tasks | 1 | design | 45e926a102414978f799dd02fab3bc9b7488974e | dab53bb04147262173c92de210b3fb6c7d47502a:67c628759b5e2290037b83465fe3f95ad1d7d4d0 | CHANGES: 1 MAJOR, 3 MINOR (all fixed) |
| Review tasks | 2 | design | 45e926a102414978f799dd02fab3bc9b7488974e | b348fef6bca893b295a25720365b9ab7cadce6ad:2cc6db671ec50641cc0b0c463d97d480c3a2d36e | CLEAN (1 MINOR fixed, prose only) |
| Review spec | 2 | 2366 | 45e926a102414978f799dd02fab3bc9b7488974e | e7858d932b516b174ded19fa8850dfb77503791a:be5c996c612a2fdcdfbb83666781a078f69aea9b | CLEAN (round 2 design verdict, scoped to PR 2366) |
| Review plan | 2 | 2366 | 45e926a102414978f799dd02fab3bc9b7488974e | 6be8ae345c17cf6a60048dc813b21cd11d326577:0baf848901a5c0399ae2f1bf4a35faa8feff8d95 | CLEAN (round 2 design verdict, scoped to PR 2366) |
| Review tasks | 2 | 2366 | 45e926a102414978f799dd02fab3bc9b7488974e | b348fef6bca893b295a25720365b9ab7cadce6ad:2cc6db671ec50641cc0b0c463d97d480c3a2d36e | CLEAN (round 2 design verdict, scoped to PR 2366) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

Milestone M1 unit handed over at the 150k context cap. Done and committed: T001–T015 (core
`TerminalMark`; `client_api::commands` with `SessionCommand`, `TerminalReason`, `CommandTracker`; the
wire fields and `transcript_commands`; regenerated schema and TS; the orchestrator open and relay).
Green: `cargo test -p micold-core` (lib `client_api::*`, test `main`), `cargo test -p micold-daemon
--test orchestrator ws_structured::` (20 passed), `pnpm --filter @micold/protocol typecheck`. The
branch is local only: no push, no PR yet. Next: T016 (compat test in
`packages/protocol/tests/real/transcript.test.ts`: the old `RealOrchestratorApi` ignores `commands`
and `transcript_commands`), tick it, then verify.md from step 1 (no review has run yet). `pnpm
install` was run in this worktree (needed for `scripts/api-types.sh`).

## Open escalation

None.

## Follow-ups not done

None.
