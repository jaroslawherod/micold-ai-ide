# Autopilot ledger — #2349 mcp-late-confirmation

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2349 "Web client: MCP confirmation follow-ups (late confirm, denied/expired reporting, kind e2e)" (switched from the bug flow: new behaviour past the bug cap; old ledger specs/quick/2026-12-10-2349-mcp-confirmation-follow-ups.autopilot.md); labels: bug (now flow:feature)
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2349
- **Worktree branch**: fix/2349_web-client-mcp-confirmation-follow-ups-late
- **Started**: 2026-12-10
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2355 | design (spec, plan, tasks) | merged | 5d4ed3adecdafa04b20e00995f4a2fd28d3373ca |
| #2488 | M1 | merged | bd2195d93f74ab06eda514ef161979bffe56dee1 |
| #2493 | M2 | merged | 53c5ec5b5b1290722e523267c443b89e6ebda15c |
| #2501 | M3 | merged | c4ef31e45484332b18cc6675d3ef73c479b5f69b |
| #2509 | close | open | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | Late confirmation by follow-up call: `pending` with id, 10 min retained prompt, `confirmation_id` follow-up performs once after all re-checks | #2488 | merged |
| M2 | T016–T024 | full | Named confirmation outcomes with id and own message; retained prompts withdrawn on target/caller gone; audit; 034 contract | #2493 | merged |
| M3 | T025–T035 | full | Retained prompt in the client: `retained` on the wire (protocol 112, drift-M3.md), dialog wording and countdown | #2501 | merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | bug | Late confirmation | Option B: timeout reply carries the request id; prompt stays confirmable for a retained period after the unchanged 60 s timeout; agent polls once | decided by user | orchestrator prompt; specs/quick/2026-12-10-2349-mcp-confirmation-follow-ups.autopilot.md |
| D2 | bug | Denied/expired reporting | Yes: distinct error text per outcome, request id and outcome kind in the structured result | decided by user | same |
| D3 | bug | Kind e2e | Split to #2354, out of scope | decided by user | same |
| D4 | spec | Who performs a late-allowed operation | The agent's follow-up call with the id, after all checks re-run; a late Allow alone changes nothing | agent-resolved | specs/034-daemon-mcp-server/contracts/mcp-tools.md (check order, Results); crates/micold-daemon/src/state.rs DaemonState::confirm; confirmed in clarify: contracts/mcp-tools.md "abandoned: nothing changes" when no caller waits |
| D5 | spec | Retained period and follow-up shape | 10 min after the 60 s wait; same tool call with the id added, follow-up waits up to 60 s | agent-resolved | spec.md#Assumptions; confirmed in clarify: 10 min expiry precedent specs/1733 FR-005, specs/1951 FR-010; no polling tool in specs/034 contracts/mcp-tools.md |
| D6 | plan | Follow-up argument | `confirmation_id` (integer >= 1) on the six confirming tools incl. send_parent_input, parsed beside `Operation` | agent-resolved | research.md R1 |
| D7 | plan | Restart-unique ids | seed next_id with wall-clock ms x 1000 (< 2^53), no persistence | agent-resolved | research.md R2 |
| D8 | plan | Retained announcement | re-send ConfirmationRequested with `retained: true`, protocol 109 -> 110, client API PendingConfirmation.retained | agent-resolved | research.md R8 |
| D9 | plan | Follow-up target/process binding | resolved target, pty/turn or loss compared at follow-up; mismatch -> conflict, allow spent (extends FR-017 to all tools) | agent-resolved | plan review round 1 F1/F2; data-model.md *Target and binding re-check* |
| D10 | tasks | M1 has 15 tasks (> ~10): split US1? | Kept whole: scenarios 5-7 (re-checks, binding, loss) guard the allow itself; shipping the allow without them would let a late allow act on a restarted process or a changed worktree. Wire `retained` flag moved to M3 with the dialog (M1 re-announces with the existing message and a 10 min `expires_in_ms`) | agent-resolved | milestones.md rule 3; data-model.md *Target and binding re-check* |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | design | 539e88e1da2410ec7da9f5f3ba8881108ef61eaa | cd2c3d96b4e066105385aede47b422e6fc762d74:1fc4d963c3f0d68e42c8413419773e0634a24164 | CHANGES: 3 MAJOR 3 MINOR, all fixed (FR-011 arg match, unique ids, id check order FR-005, FR-017, follow-up connection close) |
| Spec | 2 | design | 0d39560a9c50391cf7435de5e96e6691ac64bb1f | 9b1cf7ccdb4caad9262f58fb46e199d6c9a48909:539e88e1da2410ec7da9f5f3ba8881108ef61eaa | CLEAN: 2 MINOR fixed, prose only (FR-004 wording, failed re-check leaves allow unused) |
| Plan | 1 | design | fc508800e58c1849c6b65d9646a292d63859c1b6 | 7b11bdafd9504f95522e2949d55279c954f1c085:915837a8e965351e43bc9beae9c21d7cc050bf67 | CHANGES: 2 MAJOR 2 MINOR, all fixed (target re-check for send_parent_input, pty/turn binding across retention, policy-no-longer-confirms ends request, FR-016 audit test) |
| Plan | 2 | design | fc508800e58c1849c6b65d9646a292d63859c1b6 | 145c22272373bd7b301911e4be283b71f0ec44d0:fc508800e58c1849c6b65d9646a292d63859c1b6 | CLEAN |
| Tasks | 1 | design | 9c144c3c52119949e5fec7752b471f21c00ab356 | 00e11d7d7e5c6b770128b8b2ce675bbb46f3ed85:922f765d0a06b61c45d2c31a4ef3f2b8a128ad05 | CLEAN: 3 MINOR fixed, prose only (M3 Verify, M1 checkpoint wording, T014 test-first, T017 s3 dedupe); analyze: 0 CRITICAL/HIGH, 3 MEDIUM 6 LOW fixed in 922f765d0 |
| Design PR | 1 | 2355 | b3ba9692af8a0e0aa5b049f021ac4937d62474c6 | 955cedd4ad4c8353d1167e2c315945d6b3954349:6a93d51b539fb87feda1f68eba45acad61faad2e | CHANGES: 2 MAJOR 3 MINOR, all fixed in b3ba9692a (CallKey hashes full text not Debug; FR-018 + US1 s8 target/binding re-check spends allow; T030 version pins; pending message; M1 Verify whole mcp_cross_session) |
| Design PR | 2 | 2355 | b3ba9692af8a0e0aa5b049f021ac4937d62474c6 | 71f62125186639f3e18420b061f42847f274820a:b3ba9692af8a0e0aa5b049f021ac4937d62474c6 | CLEAN |
| A | 1 | M1 | 843516c213876673f90bc6be8935d51852d34f93 | 44542d7cb5e2e9fed7869f4f375b392c5d97005c:6ad597d2ed9b20cda37cf54afa0f318953232e61 | CLEAN 2 important 4 nit; 3 fixed in 7cfddda56 (follow-up wait-end race, detach keeps a later waiter, no-op stop follow-up spends), guide wording narrowed (prose only), 3 declined (see below) |
| B | 1 | M1 | 843516c213876673f90bc6be8935d51852d34f93 | bd2fb0727da0ae96e5b2897900dfaa1c6818f628:7cfddda5635673f413f49bec87875fd4bb534b47 | CLEAN 1 MAJOR fixed (plan drift: drift-M1.md, record only, no new round) 2 MINOR (red evidence not recorded for registry/glue, noted; MISSING spec refs recorded in drift-M1.md) |
| A | 1 | 2493 | 8a81240c2f61a94cde39e99172a828c14063ee04 | 9b2bf8873336840630734d308315d2943bcb2ee6:8a81240c2f61a94cde39e99172a828c14063ee04 | CLEAN 3 MINOR fixed in 9b68a9403 (caller-stopped follow-up assertion, user-guide and contract audit wording) |
| A | 2 | 2493 | 8a81240c2f61a94cde39e99172a828c14063ee04 | 9b2bf8873336840630734d308315d2943bcb2ee6:8a81240c2f61a94cde39e99172a828c14063ee04 | CLEAN |
| B | 1 | 2493 | 8a81240c2f61a94cde39e99172a828c14063ee04 | 9b2bf8873336840630734d308315d2943bcb2ee6:8a81240c2f61a94cde39e99172a828c14063ee04 | CHANGES 2 fixed in 9b68a9403 (cycle-log entry, drift-M2.md) |
| B | 2 | 2493 | 8a81240c2f61a94cde39e99172a828c14063ee04 | 9b2bf8873336840630734d308315d2943bcb2ee6:8a81240c2f61a94cde39e99172a828c14063ee04 | CLEAN |
| A | 1 | 2501 | c6ef19023f6e1403066845bc17bc184958093afd | 32c2b657ca6f2127bd78405641afdfbd3d7c032e:d78a8f194807f0dc29645ba2c72437839333d09f | CLEAN: 1 MAJOR (T028 daemon test) fixed, 1 MINOR fixed |
| B | 1 | 2501 | c6ef19023f6e1403066845bc17bc184958093afd | 32c2b657ca6f2127bd78405641afdfbd3d7c032e:d78a8f194807f0dc29645ba2c72437839333d09f | CLEAN after fixes: T028 test, drift-M3.md, cycle-log fixed; round 2 CLEAN |
| B | 2 | 2501 | c6ef19023f6e1403066845bc17bc184958093afd | 32c2b657ca6f2127bd78405641afdfbd3d7c032e:d78a8f194807f0dc29645ba2c72437839333d09f | CLEAN |
| A | 2 | 2501 | c8f135b6efbf8d1e93264a34aba1b8a268dcc603 | 69dfc2c54a9753b59fc767ebd053deb4f1bff2ce:c8f135b6efbf8d1e93264a34aba1b8a268dcc603 | CLEAN: fix diff since c6ef19023 (46445a1fb retained expectation; rest is main merges), sonnet re-review |
| B | 3 | 2501 | c8f135b6efbf8d1e93264a34aba1b8a268dcc603 | 69dfc2c54a9753b59fc767ebd053deb4f1bff2ce:c8f135b6efbf8d1e93264a34aba1b8a268dcc603 | CLEAN: fix diff since c6ef19023, sonnet re-review |
| A | 3 | 2501 | e9aa330cc5c963db07eb1e2e91a9f783941e3dfe | 3092d01fc39997a1d2435a35fd8d023531ef9d45:e9aa330cc5c963db07eb1e2e91a9f783941e3dfe | CLEAN: fix diff since c8f135b6e (main merge only, PR 2499), sonnet re-review; tsc and 195 jest pass |
| B | 4 | 2501 | e9aa330cc5c963db07eb1e2e91a9f783941e3dfe | 3092d01fc39997a1d2435a35fd8d023531ef9d45:e9aa330cc5c963db07eb1e2e91a9f783941e3dfe | CLEAN: fix diff since c8f135b6e (main merge only), sonnet re-review |
| A | 1 | 2509 | 74eef20843b5c4c7661da13b549b48128a38d163 | 3a888914ed4c626eb618a0bec0c3be9ac20d8178:74eef20843b5c4c7661da13b549b48128a38d163 | CLEAN 3 MINOR: stale line refs and count label fixed, CI claim checked (ci complete SUCCESS on 2488, 2493, 2501) |
| B | 1 | 2509 | 74eef20843b5c4c7661da13b549b48128a38d163 | 3a888914ed4c626eb618a0bec0c3be9ac20d8178:74eef20843b5c4c7661da13b549b48128a38d163 | CHANGES 1 MAJOR 3 MINOR, all fixed, prose only (Phase 7 disposition, quickstart command, drift pointer, red-reasoned notes) |
| A | 2 | 2509 | bf3fa40100c0c4a2671489c7936615ed9df67fc2 | 5f53a31160c69177c176dd501487dc1244fc5fcf:bf3fa40100c0c4a2671489c7936615ed9df67fc2 | CLEAN: A round 1 CLEAN, carried |
| B | 2 | 2509 | bf3fa40100c0c4a2671489c7936615ed9df67fc2 | 5f53a31160c69177c176dd501487dc1244fc5fcf:bf3fa40100c0c4a2671489c7936615ed9df67fc2 | CLEAN: sonnet re-review of fix diff, 1 MINOR fixed (drift-M3 pointer), prose only |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | A | stop_session/delete_session and structured send bind `Binding::None`, so a restart is not a changed target | data-model.md *Binding* table binds stop/delete to `None` by design: they act on the session record, which a restart does not change; a structured message goes to the same conversation. The user guide over-promised and was narrowed to terminal process / turn |
| M1 | A (nit) | an allow is spent when `running()` fails after the binding check (same Arc, PTY exited) | FR-018: a target process that is not the one the prompt was about spends the allow; an exited process is that case |
| M1 | A (nit) | `pending` message says 60 s / 10 min on a follow-up's `pending` | MINOR: the message is a fixed text today; M2's per-outcome messages (T016-T018, FR-010) are the place to word a follow-up's `pending` by the time left |

## Handover

None.

## M2 notes

Review A (opus): CLEAN, 3 MINOR (audit docs wording, contract logging wording, follow-up in the caller-stopped test): fixed. Review B (sonnet): CHANGES, cycle-log and drift-M2.md missing: added; its Verify did not run (build lock held by another worktree), the unit ran the same suites itself: mcp 295, mcp_cross_session 41, mcp_audit_log 12 passed. Scoped gate: fmt, clippy green; micold-core `terminal_history_store` file-mode test fails in the agent sandbox (unrelated). Not done by design: a first call allowed within 60 s logs no confirmation id (Allowed carries none).

## Open escalation

None.

## Follow-ups not done

- Close unit: tdd-verify FAIL on finding 1 (no recorded red for three cycle groups) accepted, T038/T041/T042 declined (tasks.md Phase 7). Jest `retained` case (T040) is verified by CI only.

- Kind e2e of the confirmation flow: #2354.

- M3 PR #2501 red fix: confirmations.test.ts expectation gained `retained: false` (test-only; Jest 1948 pass locally). No new review round (test expectation only).
