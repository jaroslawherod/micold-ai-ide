# Autopilot ledger — #2206 structured-auto-permission-mode

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "Run structured Claude Code sessions in auto permission mode by default" (issue #2206, jaro: "the claude should run in automode"); labels: enhancement, flow:feature
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2206
- **Worktree branch**: claude/project-thread-gikhsm
- **Started**: 2026-12-06
- **Phase**: done
- **Next step**: handoff (merge #2217, then the close PR; close issue #2206)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2211 | Design | merged | 9d4f8a3 |
| #2214 | M1 explicit Auto | merged | 4dc5169 |
| #2217 | M2 web control and Auto default | open (CI running, not merged when the close unit started) | |
| close | Close-out | PR opened by the orchestrator from the close branch (stacked on #2217) | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T018 | full | explicit Auto: core, daemon, API, kind e2e | #2214 | merged |
| M2 | T019–T025 | full | web control and Auto default | #2217 | PR open, CI running |

## Notes

- During the main merge into M2 (`8e0022d`, `ed2756b`) the orchestrator resolved the #2207 conflicts (structured ticked by default) in `NewSessionDialog` and the `promptPrefill` tests; `89cb35b` then updated the prefill expectations to carry Auto.
- Close: review B was CLEAN for M1 and M2, so `speckit-converge` was skipped; `drift-M1.md` and `drift-M2.md` hold the plan drift. `tdd/verification.md` is PASS_WITH_GAPS (quick audit, no mutation). The orchestrator added `4d1f224` (Playwright stack e2e `structured.spec.ts` "#2206 US1" and the stack stand-in `fake-cli/claude` reporting the launched mode; 6/6 chromium locally), so the close PR touches test code. Main-break fix `2040163` on M2: #2207's new `SessionSummary` test initializer lacked M1's `auto_unavailable`, which broke main's clippy after M1 merged.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Existing sessions persisted as Default | Keep Default; no migration | agent-resolved | spec.md#clarifications |
| D2 | spec | Where the Auto default lives | In creators (web client etc.); wire's absent value stays Default | agent-resolved | spec.md FR-005 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec 2206 | 1 | spec.md | af3ece1c2574a84e75885583232f9bb2d252b491 | 5cdfba2dad85a6e33d5bbc176f9be2e0088711cf:3b64344aee37720722fa19968f9b427f23e13976 | CHANGES (F1-F3 MAJOR, F4-F6 MINOR; all fixed) |
| Spec 2206 | 2 | spec.md | af3ece1c2574a84e75885583232f9bb2d252b491 | de46f80317cd98e9ab9e4799e0133bac74925f8d:af3ece1c2574a84e75885583232f9bb2d252b491 | pending |
| Spec 2206 | 2 | spec.md | c499754f76999c868efecafde9afec8a2918eb8c | de46f80317cd98e9ab9e4799e0133bac74925f8d:af3ece1c2574a84e75885583232f9bb2d252b491 | CLEAN (F1-F2 MINOR, fixed) |
| Plan 2206 | 1 | design | 7bb1ca41225de3a9c640cf5ee492316dd826f305 | fa71fc2eaa79f5e8e6abbd295cae4a1ea645f671:7bb1ca41225de3a9c640cf5ee492316dd826f305 | pending |
| Plan 2206 | 1 | design | e9557b88d60805a6eb75db5f4cbda0f66697f3b0 | fa71fc2eaa79f5e8e6abbd295cae4a1ea645f671:7bb1ca41225de3a9c640cf5ee492316dd826f305 | CHANGES (F1-F5 MAJOR, F6-F8 MINOR; all fixed in e9557b88d60805a6eb75db5f4cbda0f66697f3b0) |
| Plan 2206 | 2 | design | e9557b88d60805a6eb75db5f4cbda0f66697f3b0 | d86cadda633acee651d64ef6e146a9feddbb91c4:e9557b88d60805a6eb75db5f4cbda0f66697f3b0 | pending |
| Plan 2206 | 2 | design | e9557b88d60805a6eb75db5f4cbda0f66697f3b0 | d86cadda633acee651d64ef6e146a9feddbb91c4:e9557b88d60805a6eb75db5f4cbda0f66697f3b0 | CHANGES (F1-F2 MAJOR, F3 MINOR; all fixed in 7c289a1ddc689bf54705bb51de81ab1808abfee5) |
| Plan 2206 | 3 | design | 7c289a1ddc689bf54705bb51de81ab1808abfee5 | e50e74b2ee87946f65be015f16532bf51ec276c0:7c289a1ddc689bf54705bb51de81ab1808abfee5 | pending |
| Plan 2206 | 3 | design | bb874e7803d74edb6a3397f1b5cce64b3d10b855 | e50e74b2ee87946f65be015f16532bf51ec276c0:7c289a1ddc689bf54705bb51de81ab1808abfee5 | CLEAN (F1 MINOR, fixed prose only) |
| Tasks 2206 | 1 | design | 1bb4b302eb9572d7e94299189099c592d7dd431f | 2c26eb9e507cf571bc7c4fd637d17372f94aacc6:1bb4b302eb9572d7e94299189099c592d7dd431f | pending |
| Tasks 2206 | 1 | design | 8ae4d92ce52c0bdf1be2ee3192453f8a64c2d1f5 | 2c26eb9e507cf571bc7c4fd637d17372f94aacc6:1bb4b302eb9572d7e94299189099c592d7dd431f | CHANGES (F1-F4 MAJOR, F5-F7 MINOR; all fixed in 8ae4d92ce52c0bdf1be2ee3192453f8a64c2d1f5) |
| Tasks 2206 | 2 | design | 8ae4d92ce52c0bdf1be2ee3192453f8a64c2d1f5 | 7279c0fc954485326b079c233fd2f91a2fd52cfa:4f703e42aa17c49c0f2d2ad6d010d72dcc01df77 | pending |
| Tasks 2206 | 2 | design | 97c9c796f2d2c39d20be2d7c249faf52ce1e4411 | 7279c0fc954485326b079c233fd2f91a2fd52cfa:4f703e42aa17c49c0f2d2ad6d010d72dcc01df77 | CHANGES (F1-F2 MAJOR, F3-F4 MINOR; all fixed in 97c9c796f2d2c39d20be2d7c249faf52ce1e4411) |
| Tasks 2206 | 3 | design | 97c9c796f2d2c39d20be2d7c249faf52ce1e4411 | fc3faf83c7b58d51592fec590b3a6b0f1cb1e33a:97c9c796f2d2c39d20be2d7c249faf52ce1e4411 | pending |
| Tasks 2206 | 3 | design | 97c9c796f2d2c39d20be2d7c249faf52ce1e4411 | fc3faf83c7b58d51592fec590b3a6b0f1cb1e33a:97c9c796f2d2c39d20be2d7c249faf52ce1e4411 | CLEAN |
| Milestone M1 A | 1 | M1 diff | 07e130882494c3f31f0696debb2309f0b70bd115 | 81b4bed9ffa29b942331fbb74000889c3a1263fa:07e130882494c3f31f0696debb2309f0b70bd115 | pending |
| Milestone M1 B | 1 | M1 diff | 07e130882494c3f31f0696debb2309f0b70bd115 | 81b4bed9ffa29b942331fbb74000889c3a1263fa:07e130882494c3f31f0696debb2309f0b70bd115 | pending |
| Milestone M1 A | 1 | M1 | 668271e756635f236026998f879847e3b48b7096 | 81b4bed9ffa29b942331fbb74000889c3a1263fa:07e130882494c3f31f0696debb2309f0b70bd115 | CHANGES (1 MAJOR fixed, F2/F3 fixed, F4 declined) |
| Milestone M1 B | 1 | M1 | 668271e756635f236026998f879847e3b48b7096 | 81b4bed9ffa29b942331fbb74000889c3a1263fa:07e130882494c3f31f0696debb2309f0b70bd115 | CLEAN (2 MINOR fixed) |
| Milestone M1 A | 2 | M1 | 668271e756635f236026998f879847e3b48b7096 | 08e0a41fb88c463fd5bfceee15d40a43889c1861:668271e756635f236026998f879847e3b48b7096 | pending |
| Milestone M1 A | 2 | M1 | 668271e756635f236026998f879847e3b48b7096 | 08e0a41fb88c463fd5bfceee15d40a43889c1861:668271e756635f236026998f879847e3b48b7096 | CLEAN (sonnet) |
| Milestone M2 A | 1 | M2 | c08cd080f9f7b374d064f2b27014b96fb174d960 | e8106deca064a1a83ec499dcf28943d737957237:c08cd080f9f7b374d064f2b27014b96fb174d960 | pending |
| Milestone M2 B | 1 | M2 | c08cd080f9f7b374d064f2b27014b96fb174d960 | e8106deca064a1a83ec499dcf28943d737957237:c08cd080f9f7b374d064f2b27014b96fb174d960 | pending |
| Milestone M2 A | 1 | M2 | 02f9646772dd1556f5d6911d02aef054cb91c5f6 | e8106deca064a1a83ec499dcf28943d737957237:c08cd080f9f7b374d064f2b27014b96fb174d960 | CHANGES (4 MINOR, all fixed: F1 re-pick, F2 enabled, F3 stale failure, F4 useChipRequest) |
| Milestone M2 B | 1 | M2 | 02f9646772dd1556f5d6911d02aef054cb91c5f6 | e8106deca064a1a83ec499dcf28943d737957237:c08cd080f9f7b374d064f2b27014b96fb174d960 | CLEAN (2 MINOR: F1 test added, F2 noted in PR body) |
| Close 2206 | 1 | close | b540c1d21fb46e1d1b0f3049b0a235ad6fa8bb7e | daef1be16fad2e4c7ff96cbe0691062a517cc6c8:b540c1d21fb46e1d1b0f3049b0a235ad6fa8bb7e | pending |
| Close 2206 | 1 | close | 2d6a612bf317746bc8fd5bde8cceb36050219643 | daef1be16fad2e4c7ff96cbe0691062a517cc6c8:b540c1d21fb46e1d1b0f3049b0a235ad6fa8bb7e | CHANGES (F1-F2 MAJOR, F3-F4 MINOR; all fixed in 2d6a612bf317746bc8fd5bde8cceb36050219643) |
| Close 2206 | 2 | close | cc2173c5c968317f7dcb7b21be298c008206cad7 | 32a64c5129e98e9a4557b1d9df0d0c8c49a9d33f:cc2173c5c968317f7dcb7b21be298c008206cad7 | pending |
| Close 2206 | 2 | close | cc2173c5c968317f7dcb7b21be298c008206cad7 | 32a64c5129e98e9a4557b1d9df0d0c8c49a9d33f:cc2173c5c968317f7dcb7b21be298c008206cad7 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | A r1 F2 (second half) | count only the first init of a run launched with auto | a later `default` init while Auto is stored means the CLI is not in Auto, which is what the flag states; no per-run state to key on. The counter half is fixed |
| M1 | A r1 F4 | capability check before daemon resolution | unobservable: the ws layer answers not_permitted for an unknown daemon before the directory runs (test written for not_found failed with that answer) |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- SC-002 (jaro): a real-account manual check that a structured session in Auto completes routine edits and commands with 0 permission cards from routine requests, and that a request the classifier hands over raises exactly one card. Cannot run in the cloud; record the result in the close PR.
- SC-006: the one-off check that the kind probe fails on a build without the Auto default is not recorded.

- Facts for plan: `PermissionMode` (crates/micold-core/src/session.rs) gets `Auto` last (postcard indices); `launch_args` in crates/micold-core/src/structured/permission/mod.rs; report mapping in crates/micold-daemon/src/state.rs (~8074); web create path crates/micold-daemon/src/orchestrator/directory.rs:1109 passes `PermissionMode::default()`; (historical, from design: the web client had no mode control and the `ui` suite was a placeholder, so the kind assertion extends scripts/local-stack-session-probe.sh; M2 added the control and `4d1f224` the Playwright stack e2e.)
