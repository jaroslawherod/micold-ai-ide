# Autopilot ledger — #1952 claude-credentials-per-daemon

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1952 (Claude credentials per daemon: Bedrock/Vertex/Foundry files, Claude sign-in state in web client); labels: flow:feature, effort:low
- **Kind**: feature
- **Effort**: low
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #1952
- **Worktree branch**: feat/1952_triage-claude-credentials
- **Started**: 2026-12-08
- **Phase**: milestone M3 (implementing)
- **Next step**: M3 review A round 2 (scoped, sonnet) on the fix diff, then review B, visual pass, PR
- **M3 unit**: model opus, effort high, flow feature (full)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2288 | Design | merged | a31d1db58412aac948f6e0d31d0408f582bc64c5 |
| #2335 | M1 | merged | f541dfba563a63355c0775f30a01610c0b232da9 |
| #2660 | M2 | merged | 2d8a0c2b6aeb82858cf226c521e433f7cec8216c |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T010, T008a | full | Provider routes (Bedrock/Vertex/Foundry) and docs | #2335 | merged |
| M2 | T011–T015, T014a, T015a | full | Claude state report on daemon and wire | #2660 | merged |
| M3 | T016–T019, T018a | full | Claude state in the web client | #… | running |

### M3 tasks and gates

| Task | State | Assignee | Model | Effort | Gates run | Gates excluded (reason) |
|---|---|---|---|---|---|---|
| T016, T017 | done | M3 unit | opus | high | client jest (settings tests), `tsc` of client and protocol, protocol tests | Rust scoped gate (no Rust change); e2e (on demand, CI) |
| T018a, T018 | done | M3 unit | opus | high | client jest (transcript test), `tsc` | same |
| T019 | done | M3 unit | opus | high | `check-doc-set-complete.sh` | build (docs only) |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | plan | Foundry departs from path-only: daemon reads the key file at launch and sets ANTHROPIC_FOUNDRY_API_KEY on the Claude launch env only, never logged or relayed | Accepted: the issue says the daemon passes credentials to the Claude Code process | orchestrator | research.md#D1 |
| D2 | tasks | US3 (docs) folded into M1; no Polish milestone (doc-only work left to close unit); M2 backend / M3 client split of US2 avoids half-wired UI | agent-resolved | agent-resolved | tasks.md#Milestones |
| D3 | M1 | T010 (a test reading docs/user-guide) is not built: `documentation_is_not_read.rs` forbids tests reading `micold-docs` paths, since CI skips builds for doc-only changes | agent-resolved: docs checked by review B against quickstart §A | agent-resolved | crates/micold-core/tests/documentation_is_not_read.rs; .gitattributes |
| D4 | M1 | Full gate red locally on 2 tests in `crates/micold-core/src/process.rs` (`terminate_also_ends_a_descendant_in_its_own_process_group`, `a_child_exiting_between_the_look_and_the_reap_still_loses_its_tree`); the other 96 failures of the first run did not recur on `mise run test-core` | sandbox-environmental: this branch does not touch process.rs (`git diff origin/main...HEAD -- crates/micold-core/src/process.rs` is empty); CI is the real gate. Scoped gate stayed queued behind another worktree's build past 15 min, so fmt was checked locally and clippy/tests are left to CI | agent-resolved | gate log; git diff |
| D5 | M2 | Parts 1 and 3 were killed by session restarts, not by context size | Only part 2 was a real handover; part 4 was run by the orchestrator | orchestrator | git log |

## Review rounds

- plan R1 snapshot ac39581daab9ee4a0c53078c77d315f490985b99:ac9268090212710c1a20ab71a9c5553ba608edc2 CHANGES; R2 snapshot 2f7e3dddff30b99a92ef3672c588f49699758b3e:ac9268090212710c1a20ab71a9c5553ba608edc2 CLEAN

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | b7a7f81b6677452b108c125e0d2a6a1a48823227 | 1431f67753d48c1ea7632af18bde2428e371682f:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 3 MAJOR, fixed |
| Spec | 2 | fix diff | b7a7f81b6677452b108c125e0d2a6a1a48823227 | same | CLEAN (2 MINOR fixed, prose only) |
| plan | 2 | diff | c36d8e74a554aebe28dd9cef4c88ab6f27042986 | 2f7e3dddff30b99a92ef3672c588f49699758b3e:ac9268090212710c1a20ab71a9c5553ba608edc2 | CLEAN |
| tasks | 2 | design | a9990d993de968599d4180b589e06ff4294de859 | 0ecd89b2197ecd5bef8456ab1bc08e811e41331c:5c7cfe5137c21d903bd129b533f9a6153575b684 | MINOR-ONLY (R1 2 MAJOR fixed; R2 1 MAJOR+2 MINOR fixed, author-checked) |
| tasks | 2 | design | 802dad8e116640ca46ad6ea6a00a3c29c6bcbec9 | 8c41f9d071d1b8c22c4a5161d198c89f7c118ddd:802dad8e116640ca46ad6ea6a00a3c29c6bcbec9 | MINOR-ONLY (rebased onto main, spec files checked against #2277 changes: no conflict) |
| A (code-review) | 1 | M1 | d0830c1337ff97841a9caec99467453c15d9cdc5 | c9f0afd8aba574ee6ade446be0d97b4236003ffd:d0830c1337ff97841a9caec99467453c15d9cdc5 | CHANGES: F1/F2/F4 fixed, F3 declined |
| B (conformance) | 1 | M1 | d0830c1337ff97841a9caec99467453c15d9cdc5 | c9f0afd8aba574ee6ade446be0d97b4236003ffd:d0830c1337ff97841a9caec99467453c15d9cdc5 | CHANGES: drift and tests fixed, cycle-log declined, Verify run (gate output) |
| A (code-review) | 2 | M1 | 028c939ac2ca9b31260e387cb19201f53502e649 | 67289e1a932d380dc9e6b606e0f4cd69eeb7d063:028c939ac2ca9b31260e387cb19201f53502e649 | CLEAN (full round after rebase: snapshot stale; round-1 fixes confirmed) |
| B (conformance) | 2 | M1 | 028c939ac2ca9b31260e387cb19201f53502e649 | 67289e1a932d380dc9e6b606e0f4cd69eeb7d063:028c939ac2ca9b31260e387cb19201f53502e649 | CLEAN (full round after rebase; Verify not run, build lock held; 1 MINOR accepted gap) |
| A (code-review) | 1 | M2 | 110eb84835fb00f913b2925f85824f5657011f10 | fd6d2d293fc93945c8171d66fc033e712c7f6302:b786448cfedaf4576b35b9d28481f58c6de50991 | CHANGES: F1 probe env, F5 inflight guard, F6 fixed; F2/F3/F4 declined or deferred |
| B (conformance) | 1 | M2 | 110eb84835fb00f913b2925f85824f5657011f10 | fd6d2d293fc93945c8171d66fc033e712c7f6302:b786448cfedaf4576b35b9d28481f58c6de50991 | CHANGES: F1 authentication_failed trigger test fixed; F2/F3 MINOR accepted |
| A (code-review) | 2 | M2 | 94e173c775dc14ec0a2876d269651e714d1af294 | e5f565c423f244842b5bc6d2ba1a123a263ff8c2:94e173c775dc14ec0a2876d269651e714d1af294 | CLEAN (fix diff plus main merge; round-1 fixes confirmed) |
| B (conformance) | 2 | M2 | 94e173c775dc14ec0a2876d269651e714d1af294 | e5f565c423f244842b5bc6d2ba1a123a263ff8c2:94e173c775dc14ec0a2876d269651e714d1af294 | CLEAN (fix diff plus main merge; 1 MINOR accepted) |
| A (code-review) | 3 | M2 | 4c0bc177572d0cea5de921041a86b0da83c95c01 | 7217100ed063d94a71e28fbce0db325611bfd8cf:4c0bc177572d0cea5de921041a86b0da83c95c01 | CLEAN (red-CI fix: connect report only after a check, refresh by memory barrier; round-3 MAJOR on clock skew fixed and re-reviewed; combined A+B pass, 1 MINOR accepted) |
| B (conformance) | 3 | M2 | 4c0bc177572d0cea5de921041a86b0da83c95c01 | 7217100ed063d94a71e28fbce0db325611bfd8cf:4c0bc177572d0cea5de921041a86b0da83c95c01 | CLEAN (same combined pass; spec text reworded for on-connect) |
| A (code-review) | 1 | M3 | b3f99c5d11b8cce678124340ae3a520d56215688 | 3ecf0c46e013d76a721cacd0e301ee25064f641c:b3f99c5d11b8cce678124340ae3a520d56215688 | CHANGES: F1 capability gate, F2 refresh counts from answer time, F3 refresh when not signed in, F4 commit protocol test, F5 openExternalLink + clear failure: all fixed (F2 partly, see declined) |

## Declined review findings

M3 review A R1: F2 (freshness compares the browser clock with the daemon's `checked_at`) fixed in part: an answer to the row's own refresh counts from the browser time it came, so it cannot stay stale; a reported check's age still compares clocks, as `lastSeen` and certificate times in the same row do; an age on the wire would change the client API for a display hint.

M1 review A R1: F3 MINOR declined (no extra test). M1 review B R1 (part 1 and part 2, on the pre-fix tree and the fixed tree): F1 (log capture, other CLI, unreadable file) fixed by tests; F2/F3 plan drift fixed by drift-M1.md; F4 no `tdd/cycle-log.md`: declined, the tdd skills were not run for this feature (tests written with the code, WIP commit); F5 (Foundry respawn with an unreadable file) accepted gap, MINOR; docs MINOR (AUP fragment is an exact quote) declined.

Tasks R1 (opus): 2 MAJOR + 3 MINOR all fixed (test-first split tasks, T011 scope, file paths); round 2 (sonnet): 1 MAJOR (T018 split) + 2 MINOR fixed, checked by author, no round 3.

None (plan round 1: 3 MAJOR + 2 MINOR all fixed; round 2 CLEAN; one optional MINOR left).

M2 review A R1: F2 (RefreshClaudeState awaited inline in the ws request loop) declined: bounded by CLAUDE_CHECK_DEADLINE 15 s and the same pattern as GetSettings/GetPlanUsage. F3 (orchestrator `claude_states` only updated while a conversation is open; not pruned) deferred to M3 follow-up: details show the last report seen or absent. F4 MINOR (refresh takes the 2nd report as the answer) accepted, same joined in-flight check. M2 review B R1: F3 MINOR accepted. No round 2 run: fixes are small and covered by tests.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M3 (continue from here): T016–T019, T018a implemented and ticked, committed with review A round 1 fixes. `mise run client-test` (lint, typecheck, Jest 2125 passed) was green at b3f99c5d1, before the fixes; after the fixes only the claudeState, TranscriptView, daemons and lastSeen suites were run (green). Next: run `mise run client-test` detached on HEAD (node_modules installed in the worktree); review A round 2 (scoped, sonnet; snapshot 3ecf0c46e013d76a721cacd0e301ee25064f641c:b3f99c5d11b8cce678124340ae3a520d56215688); review B (conformance, sonnet); visual pass (`mise run client-e2e`); record verdicts; PR per tasks/pr.md (title `feat(1952): show each daemon's Claude state in the web client (#1952)`). Link-push follow-up (M2 A F3) considered and not done: the orchestrator keeps the last report after a conversation ends (not cleared), like memory, and the row shows the check time and a refresh when it is old; a push over the link is a protocol change outside M3's client scope. Keep it in *Follow-ups not done*.

Previous: 
None. M2 is implemented, merged with origin/main (protocol now 114), verified (`cargo check` of core and daemon with tests, claude_state tests in both crates, `scripts/api-types.sh --check`, fmt) and reviewed (A, B round 1). PR for M2 is open; clippy and the full test run are left to CI. Next: orchestrator waits on CI, then M3.

## Open escalation

None.

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
- M2: the orchestrator keeps the Claude report of a daemon only while a conversation to it is open (review A F3); consider a link push in M3.
- Plan finding: Foundry has no key-path variable, so the daemon reads the file for Foundry only (spec amended; research D1).
