# Autopilot ledger — #2198 web-client-parity-followups

- **Input**: Issue #2198 "Web client: finish desktop parity follow-ups"; owner: "proceed with webclient parity"; labels: none
- **Kind**: feature
- **Effort**: low
- **Supervised**: no
- **Issue**: #2198
- **Worktree branch**: claude/project-thread-m0mrz9
- **Started**: 2026-12-06
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2200 | design (spec, plan, tasks) | merged | f28ed2bcac0a74e06cb385853291b040ec052832 |
| #2201 | M1 worktree to session flow | merged | e3c2f6d52 |
| #2204 | M2 terminals kept across switches | merged | 3b64344ae |
| #2212 | M3 settings drawer, issue body prefill, shortcuts | merged | eaca04415 |
| #2221 | M4 transcript accuracy | merged | b7fba2a5e |
| #2224 | close the spec | open (draft) | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T009 | full | Worktree to session flow: default label, expanded open session, picked worktree, `?session=` kept | #2201 | merged #2201 e3c2f6d52 |
| M2 | T010–T019 | full | Terminals kept across switches, dialog stacking, needs-update note, transcript isolation guard | #2204 | merged #2204 3b64344ae |
| M3 | T020–T028 | full | Settings drawer, Choice checked, Edit gate, `{issue_body}`, shortcuts | #2212 | merged #2212 eaca04415 |
| M4 | T029–T035 | full | Transcript state: crashed turn, background subagent, prefill dedupe | #2221 | merged #2221 b7fba2a5e |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Default-label scope | all places naming the default worktree | agent-resolved | spec.md#Clarifications |
| D2 | plan | Hidden terminal streams | Keep scrollback visible, resume from `next` via a terminal registry outside the page; hidden sockets closed. FR-005 redefined (no "without reconnecting") | agent-resolved | TerminalView.web.tsx:57 closes hidden streams on purpose; remount per `?session=` (2061 autopilot.md:420) |
| D3 | plan | Needs-update refusal | Client only, from snapshot daemon status `needs-update`; no Rust change. FR-007 reworded | agent-resolved | directory.rs `missing()` sends `refused` with `reason: None`; SessionContent.tsx:157 precedent |
| D4 | plan | Transcript mixing (F5) | No defect visible in code (`key={sessionId}`, per-view state, stale handles ignored); M2 ships a guard e2e, no store; if it fails the cause becomes a task | agent-resolved | SessionContent.tsx:155, TranscriptView.tsx:152-187 |
| D5 | plan | `attentionSessions` (F6) | Dropped: already deleted in 2174 M4a | agent-resolved | drift-M4a.md:10 |
| D6 | tasks | speckit-analyze | Forked skill needs an Agent (absent in cloud): consistency checked by hand. FR-001..011 each map to a task, a user-guide task sits in every milestone, all four tiers `full`. Round 2 fix: the orchestrator issue list has no body and the daemon renders the template, so T025 carries `{issue_body}` through the wire (GithubIssue.body, RenderPromptTemplate.issue_body), Api and dialogs; T020 mock fills it; all-offline fixture mode is a `?mock-daemons=offline` URL param (no `__micoldMock` hook). Tests precede code after tasks review round 1 fixes: M1 starts with the failing e2e (T001) and Jest (T002), then i18n and stores (T003-T004); M2-M4 each add a mock-fixture task (T010, T020, T029) before their e2e | agent-resolved | tasks.md |
| D7 | tasks | Review cap | Round 3 (last allowed) returned only doc-consistency MAJORs (plan.md vs T025; M3 Verify). Fixed without a 4th review; M3's milestone reviews A/B are the check | agent-resolved | tasks.md, plan.md |
| D8 | M1 | `?session=` drop (F3) | Not reproduced: the late-listed-session e2e passes on origin/main code (sign-in and push keep it); it stays as a guard. Failing cases found and fixed instead: a remount forgot `listed` (an ended session stayed in the address on Back) and the sidebar's opened/closed state, now module stores. Round 1 fix (orchestrator): the default row reads "default worktree" everywhere the user sees or types it: sidebar, Overview card, picker, breadcrumb, switcher, Changes title and button, setup notification; filters (sidebar, picker, switcher) match the label, the sidebar and picker also the worktree's own name | agent-resolved | e2e/worktree-session.spec.ts, /tmp/scratch-2198/red4.log |
| D9 | M2 | T010 fixture | No fixture change: the mock hook `pushChange` already sets a daemon to `needs-update` (`e2e/terminal.spec.ts` uses it), and a third daemon changed 16 count assertions in 11 suites. The isolation guard uses two existing transcript sessions (their canned content names their id) | agent-resolved | pnpm test: 11 suites red with a d3 fixture |
| D10 | M2 | FR-006 dialog stacking, T016, T017 | Not reproduced in Chromium: a hit-test over the terminal frame with a dialog open finds the backdrop on top before the change, and `terminal-view` and `terminal-frame` are their own stacking contexts (z=0), so xterm's z-indexes stay inside. The e2e stays as a guard and `AppDialog.tsx` is untouched; if Firefox or WebKit fail it in CI, T016 becomes the fix. Isolation guard (D4) passes too: no defect found, no transcript change | agent-resolved | tdd/logs/red-m2-e2e.txt |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| spec | 1 | spec.md (opus) | a40d722 | 529d81cdd91c4a0f59aca12b8e9d62567c036bd0:a40d7223b63c8ad3d70f1de30f25963331cc1977 | CHANGES (F1-F4 MAJOR, F5-F7 MINOR; all fixed) |
| spec | 2 | spec.md fixes (sonnet) | 9baec22 | 9baec22c34ff5f99038f5e0dd3a05d465b94259a:1767d9ab977ec558f484b062e3dd30c2fe9568f6 | CLEAN (1 MINOR: FR-003 lifetime; fixed in clarify) |
| plan | 1 | plan.md, research.md, data-model.md (opus) | 1ed83d213a93f0222f365b5de905655cbe79f8e9 | 337696050bebfb6489112d04b40f5d042bb540cf:5a60ef21fc9c1fa3eacbbd57b50c80d2bee1c315 | CHANGES (F1-F5 MAJOR, F6-F8 MINOR; all fixed) |
| plan | 2 | plan fixes (sonnet) | 930e152aa | 3f1bd4cd1ed430a1f3ef46ca671f6355897aa616:930e152aacfc0c183a8fbb93550a45b821836967 | CLEAN (3 MINOR F1-F3: needs-update status path via SessionContent/TerminalPanes, Jest row, index.tsx path + sign-out reset; fixed, prose only) |
| tasks | 1 | tasks.md, milestones (opus) | e293a655c | c3d74aeb4fb85c8282b8ef030cce163d701e3b5e:13b15ac8fd701466bb49a623aea22c2bd1d1319d | CHANGES (F1-F2 MAJOR, F3-F5 MINOR; all fixed) |
| tasks | 2 | tasks.md fixes (sonnet) | 29dad4768ee42179a55f786056acbff2e8aedc3b | 5f195afbfb04caf0286242d7195df9bdd6bb4d10:e293a655c3aeb9c683f64641fd46bd7d2defc0b8 | CHANGES (F1-F2 MAJOR: {issue_body} not carried by Api/wire, offline daemon not "no daemon online"; F3-F4 MINOR; all fixed in the next commit) |
| tasks | 3 | tasks.md round 2 fixes (sonnet, scoped) | 076ed292dfec18a4164e9a9063506678ff4439da | 69316c8ae332bc08d946b0a1c1688a6ebd99e48f:076ed292dfec18a4164e9a9063506678ff4439da | CHANGES (F1-F2 MAJOR: plan.md not reflecting additive Rust/protocol change; M3 Verify/T028 lacking api-types, test-core, gate; F3-F4 MINOR: daemon prefill test, T020/T025 api.ts dependency; all fixed, no 4th review) |
| review A | 1 | M1 | 8d6163f8540c36a3f447fbe16776e4080f25122a | ea369a81f46748d90f597f3178c9184d67072aa6:8d6163f8540c36a3f447fbe16776e4080f25122a | CHANGES (F1 MAJOR default label missing on Changes button and SetupTag; F2-F3 MINOR lost-session reset, test reset; all fixed) |
| review B | 1 | M1 | 8d6163f8540c36a3f447fbe16776e4080f25122a | ea369a81f46748d90f597f3178c9184d67072aa6:8d6163f8540c36a3f447fbe16776e4080f25122a | CHANGES (F1 MAJOR plan drift undocumented; F2-F3 MINOR filter/switcher label, cycle-log; all fixed) |
| review A | 2 | M1 round 1 fixes (sonnet) | cd7646211f9f86173d37051451474e5357363bf1 | 9e98048b8b81369d9ffe5bbc809d0e73ef15a2b8:cd7646211f9f86173d37051451474e5357363bf1 | CLEAN (1 MINOR: ProjectSetupDialog rows used location.name; fixed with a Jest assert) |
| review B | 2 | M1 round 1 fixes (sonnet) | cd7646211f9f86173d37051451474e5357363bf1 | 9e98048b8b81369d9ffe5bbc809d0e73ef15a2b8:cd7646211f9f86173d37051451474e5357363bf1 | CHANGES (F1 MAJOR drift-M1.md not in the form plan-drift.sh accepts; F2 MINOR cycle-log red log uncited; fixed: full-path lines, red logs in tdd/logs) |
| B | 3 | M1 | b3932c4f32d75dc6899ae82c5da16528bb774d16 | b3932c4f32d75dc6899ae82c5da16528bb774d16 | CLEAN |
| review A | 1 | M2 | 373ace4ce | e3c2f6d52:373ace4ce | CHANGES (F1 MAJOR kept terminal kept its old daemon; F2-F5 MINOR disposed-xterm writes after sign-out, prune only while SessionContent mounted, needs-update wording, stale comments; all fixed) |
| review B | 1 | M2 | 373ace4ce | e3c2f6d52:373ace4ce | CLEAN (1 MINOR F1: T010/T016 ticked with no change; annotated in tasks.md) |
| review A | 2 | M2 round 1 fixes (sonnet) | 500843bd6 | 3181f8da0:500843bd6 | CLEAN |
| review B | 2 | M2 round 1 fixes (sonnet) | 500843bd6 | 3181f8da0:500843bd6 | CHANGES (F1 MAJOR SnapshotProvider.tsx missing from drift-M2.md; fixed by the orchestrator, plan-drift exit 0) |
| M3 diff A | 1 | M3 code diff (opus, high) | f54d0fe322c9c9941f2d04cec777c248b998b548 | 0bd4ebcc9c579e2afbfd8a0841e0e34b9d9c1db9:f54d0fe322c9c9941f2d04cec777c248b998b548 | CHANGES (F1-F3 MAJOR: `{issue_body}` empty against a real daemon, start-script editability failure swallowed, settings drawer state not reset; F4-F6 MINOR; all fixed) |
| M3 diff B | 1 | M3 conformance (sonnet) | f54d0fe322c9c9941f2d04cec777c248b998b548 | 0bd4ebcc9c579e2afbfd8a0841e0e34b9d9c1db9:f54d0fe322c9c9941f2d04cec777c248b998b548 | CHANGES (F1-F2 MAJOR: T022 tests, drift record; F3 MINOR; fixed) |
| M3 diff A | 2 | M3 code diff (sonnet re-round) | cd69b6d8c0e3dcd36cd93576579fa56bee126460 | 331080c575ea35cd156c2c1873b87e368d8b4e18:cd69b6d8c0e3dcd36cd93576579fa56bee126460 | CLEAN (F1 MINOR: StartupScript refresh drops cleanups; not fixed) |
| M3 diff B | 2 | M3 conformance (sonnet) | cd69b6d8c0e3dcd36cd93576579fa56bee126460 | 331080c575ea35cd156c2c1873b87e368d8b4e18:cd69b6d8c0e3dcd36cd93576579fa56bee126460 | CLEAN (F1 MINOR: stale dist-mock; fresh build passes 8/8) |
| M4 diff A | 1 | M4 code diff (code-review skill, high) | 23877df1d6c850d807f7486e84860e55fc38c359 | eaca04415:23877df1d6c850d807f7486e84860e55fc38c359 | CHANGES (4 important: background end needs the CLI's `task_notification`, never-launched background run, nested runs of a background run, idle CLI exit; 2 nits: mock trigger word, mock timer after end; fixed all but the idle exit, declined below) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M4 | A r1 | A CLI that exits while idle with a background subagent still going writes no exit entry, so the run stays shown running | Needs a daemon change to `turn.rs` `on_exit` (an exit marker outside a turn); outside M4's tasks. Listed under follow-ups. |
| M4 | A r1 | A background call answered by one error result (denied) stays running | `ContentEntry` carries no `is_error`; the interrupted/never-answered case is fixed. Listed under follow-ups. |

## Handover

- 2026-12-06 close: previous PR #2221 merge SHA b7fba2a5e. plan-drift M1-M4 run with base `<merge>^`: M1, M2 clean; M3 `apps/client/app/(app)/index.tsx` is recorded in drift-M3.md (the script's regex does not escape parentheses); M4 `packages/protocol/tests/mock.test.ts` added to drift-M4.md. Spec status Closed. No Agent tool in this unit: `speckit-tdd-verify` and the close diff review are left to the orchestrator.
- 2026-12-06: M4 merged #2221 b7fba2a5e (CI green after a diff-coverage fix; review A r1 fixes, B CLEAN). Next: close unit in a fresh thread with `/speckit-autopilot resume`; merge this handover branch in first.
- 2026-12-06 M4: base eaca04415 (#2212). Implemented T029-T035 on claude/project-thread-m0mrz9. Root cause of the crash item: `content.rs` dropped `TurnEndedWithoutResult`, so the web never saw a CLI exit; it is now a status entry with `turn_end` and a new additive `cli_exited` field (client note `transcript.cliExited`). `spawnTree` keeps a `run_in_background` run going until a second tool result names it, and ends every run on `cli_exited`. Prefill: no composer path exists; the daemon already sends the first prompt once, the e2e case is a regression guard (drift-M4.md). `attentionSessions` no longer exists. Red: tdd/logs/red-m4-e2e.txt, red-m4-jest.txt. Local: tsc, eslint, client Jest 1251, protocol Jest 225, Chromium e2e green; Firefox/WebKit left to CI. Review A r1 ran (code-review skill, high) and was fixed. No Agent tool, so review B is left to the orchestrator. Gate raw steps: fmt, clippy and api-types are green; the workspace tests fail only on the known environment tests; autopilot.test.sh failed once under load and passed alone.
- 2026-12-06: M3 merged #2212 eaca04415 (CI green incl. web e2e on all browsers and kind real-stack e2e; A r2 and B r2 CLEAN). The mcp_relay fake-upstream race (#2175 test) failed CI twice; main landed the same fix in #2215. The merge needed jaro's card in this thread (classifier blocked the PUT before it). Next: M4 (T029–T035) in a fresh thread with `/speckit-autopilot resume`; merge this handover branch in first.
- 2026-12-06 M3: implemented T020-T028 on claude/project-thread-abvqin. Local: tsc, eslint, client Jest 1232 passed, Chromium mock e2e 162 of 163 (the one miss, worktree-session "a session that ended while its entry was behind", is an M1 test that failed once under full-suite load and passed 20 of 20 alone). Red e2e: tdd/logs/red-m3-e2e.txt. Terminal keys: `?` and Alt+N already reached a focused terminal (`keptByTarget`); the e2e is a regression guard only, no fix shipped. `{issue_body}` flows GithubIssue.body (additive; daemon wire IssueRow.body too) -> NewWorktreeDialog -> Sidebar firstPrompt -> NewSessionDialog -> renderPromptTemplate(issue_body) -> facts.issue_body; Jira tickets have no body. Alt+N toast reuses `session.new.noDaemon`. Firefox/WebKit and kind e2e not runnable in cloud: left to CI. Gate (raw steps; no nextest): fmt, clippy -D warnings, api-types --check green; `cargo test --workspace` fails only on environment limits (6 root-only permission tests, a_signed_commit needs ssh-keygen, two scripts/tests shell tests need container tools); everything touching M3 passes. Reviews A and B left to the orchestrator (prompts /tmp/scratch-2198/A-prompt.txt, B-prompt.txt).
- 2026-12-06: M2 merged #2204 3b64344ae (CI green incl. web client e2e and real-stack e2e; review A r2 CLEAN, B r2 drift row fixed). Next: M3 (T020–T028) in a fresh thread with `/speckit-autopilot resume`. Same cloud notes as below; reviewers run fine as `autopilot-reviewer` subagents from the orchestrator. Force-push is refused: hand over on a fresh branch.
- 2026-12-06 M2: implemented on claude/project-thread-yb6u8z (T010-T019). Local: typecheck, lint, client Jest 1203 passed, Chromium mock e2e 152 passed (new M2 tests red before: tdd/logs/red-m2-e2e.txt). Firefox/WebKit e2e and the real-stack e2e (kind) cannot run in cloud: left to CI. No Agent tool: reviews A and B left to the orchestrator.

- 2026-12-06: M1 merged #2201 e3c2f6d52 (CI green; review A r2 CLEAN, B r3 CLEAN). jaro approved merging every #2198 PR on green (decision card). Next: M2 (T010–T019) in a fresh thread with `/speckit-autopilot resume`. Cloud: units return REVIEW-NEEDED with prompt paths in /tmp/scratch-2198 (lost with the container; regenerate); orchestrator opens PRs via REST and squash-merges after `ccr/ready_for_review`. Pushing a commit cancels the running CI.

## Open escalation

None.

## Follow-ups not done

- M4 known edge cases, a background subagent can show as running when it is not: (a) the CLI exits while idle (no daemon exit marker outside a turn, so `spawnTree` never sees `cli_exited`); (b) a background call is refused with an error (its only result is an error; carry `is_error` on `ContentEntry` and end the run on it).
- Keys typed while a returning terminal is in `opening` are dropped without a note (predates M2, but every switch-back now passes through `opening`).
