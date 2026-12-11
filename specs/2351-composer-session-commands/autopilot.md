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
- **Phase**: milestone M2
- **Next step**: M2: PR #2375 open, waiting on CI; once CI's e2e jobs are green, tick T022–T024, T033, T034, T036 in tasks.md before the merge

## Pull requests

| PR | Kind | Status |
|---|---|---|
| #2366 | design | merged 1d17c659ae697f9b50eb3ff1059fcad1a23dd72f |
| #2373 | M1 | merged 4fe172cdd50a0e4d467cc51919821833536af618 |
| #2375 | M2 | open |

## Milestones

| Milestone | Tasks | Tier | Status | PR |
|---|---|---|---|---|
| M1 — session command list on the transcript wire | T001–T016 | full | merged | #2373 |
| M2 — web `/` menu lists the session's commands (MVP) | T017–T036 | full | PR open | #2375 |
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
- M1 gate (2026-12-11): scoped gate fmt + clippy green; `cargo test --workspace --no-fail-fast` fails only host-environmental tests outside the diff (process kills, gh/git credentials, file modes, daemons refusing to start inside a session: `MICOLD_DAEMON_CONFIG is set`); all 20 `ws_structured` and the diff's core/protocol tests pass. Full gate left to CI.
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
| Review A M1 (code-review high) | 1 | 2373 | 2c5e6441ea04eaf3538d7a9dd57bc105dd820220 | 59aa1b6964f9b687b3dd7f9b5dbe01d8cf4a535d:2c5e6441ea04eaf3538d7a9dd57bc105dd820220 | CLEAN 0 BLOCKER/MAJOR; 5 declined (2 pre-existing, 3 nits) |
| Review B M1 (conformance) | 1 | 2373 | 2c5e6441ea04eaf3538d7a9dd57bc105dd820220 | 59aa1b6964f9b687b3dd7f9b5dbe01d8cf4a535d:2c5e6441ea04eaf3538d7a9dd57bc105dd820220 | CLEAN 2 MINOR (drift-M1.md; workspace run) |
| Review A M1 (code-review high) | 2 | 2373 | 13746b6487c1b191772d49c0f15f505faa460fce | 5f1f8c7100b47b6dc10ce3da504577cd21d65059:13746b6487c1b191772d49c0f15f505faa460fce | CLEAN fix diff since 2c5e644 is specs only (drift-M1.md, prose; ledger excluded), no code: carried, prose only |
| Review B M1 (conformance) | 2 | 2373 | 13746b6487c1b191772d49c0f15f505faa460fce | 5f1f8c7100b47b6dc10ce3da504577cd21d65059:13746b6487c1b191772d49c0f15f505faa460fce | CLEAN fix diff since 2c5e644 is specs only (drift-M1.md answers B's MINOR F1), no code: carried, prose only |
| Review A M2 (code-review high) | 1 | 2375 | e054e709a64584b28fea8349b3a7eb2acaf98935 | 8dacaa08538bbb7f949cb48160997c2677adb859:3a62d7f3d6500f0f2b62beeaa111a165f187b5d7 | CHANGES 2 MAJOR 3 MINOR: 4 fixed in f9bc4ee49, 1 declined |
| Review B M2 (conformance) | 1 | 2375 | e054e709a64584b28fea8349b3a7eb2acaf98935 | 8dacaa08538bbb7f949cb48160997c2677adb859:3a62d7f3d6500f0f2b62beeaa111a165f187b5d7 | CLEAN 2 MINOR (sort fixed; test-first not provable from one WIP commit) |
| Review A M2 (code-review high) | 2 | 2375 | e054e709a64584b28fea8349b3a7eb2acaf98935 | 23e5f0bbbc723d149da263c851381564dfb37a87:f9bc4ee49c87d394a94561f96a9a4758caaffceb | CLEAN 1 MINOR (no case-only name pair test) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | A (high) | `CommandTracker::observe` pairs a relaunch's new `CommandsReported` with the old `Init` | pre-existing: the daemon's `EventStream::command_list` and the transcript's `hold_command_source` build the same latest-of-each list; FR/R4 define the list that way |
| M1 | A (high) | Open loses the list once Init and CommandsReported are evicted past `MAX_EVENTS` | pre-existing history bound, not this diff; noted in *Follow-ups not done* |
| M1 | A (high) | `commands_seq` absent when the open has no list | the contract (contracts/commands-ws.md, T005) says an open without a list has neither field; R5 orders pushes against `commands_seq` only when present |
| M1 | A (high) | `unreachable!` in `From<TerminalMark> for TerminalReason` | nit: the unit test in `client_api::commands` maps every `TERMINAL_ONLY` entry, run by the gate |
| M1 | A (high) | `CommandTracker` re-holds latest Init/report like `hold_command_source` | nit: the tracker also dedups what it sent per open; a shared holder is a refactor across three crates' call sites, out of M1's scope |
| M2 | A (high) | F5: `reveal` may scroll the composer's scrolling ancestor when the menu does not overflow | it scrolls only when the highlighted row lies outside that ancestor's window, which brings the visible row into view; round 2 confirmed the decline |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Review A M1: a session whose Init and CommandsReported fall out of the bounded history (`MAX_EVENTS`) opens with no list until its next relaunch; pinning the latest of each in the daemon history would fix it (pre-existing).
- M2: `scripts/autopilot/plan-drift.sh` has no `ts`/`tsx` in its extension list, so every TypeScript path reads `UNPLANNED` (recorded in drift-M2.md).
- M2 local gate on this host: 94 Rust tests (git credential, gh shim, file modes, process groups, history) and `check-criteria-observables` case *a row outside the section does not count* fail with no Rust, script or build file changed against origin/main (host environment: a real credential/token file, setgid dirs). Not this feature's code.
