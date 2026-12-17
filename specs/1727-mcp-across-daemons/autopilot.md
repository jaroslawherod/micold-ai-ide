# Autopilot ledger — #1727 mcp-across-daemons

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1727 "feat: MCP tools across daemons (per-daemon opt-out, confirmations routed to the app)"; labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1727
- **Worktree branch**: feat/1727_triage-mcp-across-daemons
- **Started**: 2026-12-08
- **Phase**: milestone M1
- **Next step**: full gate, reviews A and B, PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2290 | Design | merged | 6c0f2f4feb8cb77d6582d0a6182a4d1c08d011d9 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T018 | full | Sessions of every daemon listed and read | #… | pending |
| M2 | T019–T023 | full | Per-daemon opt-out | #… | pending |
| M3 | T024–T026 | full | Worktrees and resumable across daemons | #… | pending |
| M4 | T027–T033, T038 | full | Confirmed input across daemons | #… | pending |
| M5 | T034–T037 | full | Start, stop, interrupt, delete across daemons | #… | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |
| D2 | milestone M1 | May M1 use a fourth part (flow cap is three)? | Yes | decided by user | orchestrator prompt 2026-12-11 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec review | 1 | spec | pending | 40beaf881f7db09ee52840ff7105876eda28c273:b7a7f81b6677452b108c125e0d2a6a1a48823227 | pending |
| Spec review | 1 | spec | 4e6a63754efcf58f5e1eee4bfa05c37b2f782165 | 40beaf881f7db09ee52840ff7105876eda28c273:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 3 MAJOR (fixed) |
| Spec review | 2 | spec | 4e6a63754efcf58f5e1eee4bfa05c37b2f782165 | 457e4a98306395e7faa1b22e6a06deb9309ae877:291fcbac3966fd7a3c600ddb781d9450b1322c97 | CLEAN (2 MINOR fixed, prose only) |
| Plan review | 1 | plan | 7ed9a3bf37b4a6354a379a0623cc1b9e030fab11 | 884382d392cdd4fad0dce1102e4c8644014f561c:eb5eb23b383b1f9d54fc2290cb87f3452a00874f | CHANGES: 5 MAJOR (fixed) |
| Plan review | 2 | plan | 7ed9a3bf37b4a6354a379a0623cc1b9e030fab11 | 6ee091b23a00d05086cc21f944134c8b76bb37b2:eb5eb23b383b1f9d54fc2290cb87f3452a00874f | CLEAN (3 MINOR fixed, prose only) |
| Plan review | 2 | plan | 7ed9a3bf37b4a6354a379a0623cc1b9e030fab11 | 6ee091b23a00d05086cc21f944134c8b76bb37b2:eb5eb23b383b1f9d54fc2290cb87f3452a00874f | CLEAN |
| Tasks review | 1 | design | b2616e28ed578e6d8804d3a5f2e7e74bb7ad7f14 | aaa671690bdca7452647bdf18de5fa2874622eec:59f548d324933a8881fa1b9452a45df1ab470a63 | CHANGES: 3 MAJOR (fixed) |
| Tasks review | 2 | design | b2616e28ed578e6d8804d3a5f2e7e74bb7ad7f14 | f938878819ddbc3777522875cfc0bc41369a0c9d:1a0135f5ca1665d25b6f6767afff89a53447fdff | CLEAN (1 MAJOR, 1 MINOR fixed, test scope and wording only) |
| Tasks review | 3 | design | 7fc98d1ffa7c49ef3644eb47e938895981e38a77 | 1cf452e0e773e4a32c378638c514db03c832f3d0:7fc98d1ffa7c49ef3644eb47e938895981e38a77 | CLEAN (rebase onto main; feature artifacts unchanged) |
| Tasks review | 4 | design | 0a2205ec99d952015125c1aa81ae1c4c74d0348f | 0f8ae3240de23e93b66a5acbe570803cd50a8a4b:0a2205ec99d952015125c1aa81ae1c4c74d0348f | CLEAN (second rebase; feature.json hunk dropped, artifacts unchanged) |
| Review A | 1 | M1 | 444784cf48f4243cafdd1bc7e7ccc4d91c4151b2 | 1eeea1e273425f19b11e744c2c8584366934e100:444784cf48f4243cafdd1bc7e7ccc4d91c4151b2 | CHANGES: 3 MAJOR fixed (tenant scope, own-prefix refs, local get_session qualified); F4/F5 handled |
| Review B | 1 | M1 | 444784cf48f4243cafdd1bc7e7ccc4d91c4151b2 | 1eeea1e273425f19b11e744c2c8584366934e100:444784cf48f4243cafdd1bc7e7ccc4d91c4151b2 | CHANGES: stale Verify log, thin T009 fixed; Verify re-run green on rebased tree |
| Review A | 1 | 2490 | f3ed38e89ebe00848979a4bd0a83f08852a72f39 | bdcd00a9d168d020e669b6e0f119d1f9895494a6:f3ed38e89ebe00848979a4bd0a83f08852a72f39 | CHANGES: 3 MAJOR fixed; delta since 444784cf4 (link fragment) reviewed CLEAN |
| Review B | 1 | 2490 | f3ed38e89ebe00848979a4bd0a83f08852a72f39 | bdcd00a9d168d020e669b6e0f119d1f9895494a6:f3ed38e89ebe00848979a4bd0a83f08852a72f39 | CHANGES: fixed; Verify green; delta since 444784cf4 reviewed CLEAN |
| Review A | 2 | 2490 | f3ed38e89ebe00848979a4bd0a83f08852a72f39 | bdcd00a9d168d020e669b6e0f119d1f9895494a6:f3ed38e89ebe00848979a4bd0a83f08852a72f39 | CLEAN (round 1 3 MAJOR fixed; delta since 444784cf4 reviewed CLEAN) |
| Review B | 2 | 2490 | f3ed38e89ebe00848979a4bd0a83f08852a72f39 | bdcd00a9d168d020e669b6e0f119d1f9895494a6:f3ed38e89ebe00848979a4bd0a83f08852a72f39 | CLEAN (round 1 findings fixed; Verify green; delta reviewed CLEAN) |
| Review B (merge delta) | 2 | 2490 | 542f270de47af96e406d0c703b19c6c2a6885f41 | a5081dc4ab4e3bcb33c6288488bfe4b26301aa3d:542f270de47af96e406d0c703b19c6c2a6885f41 | CLEAN (merge of origin/main: F1 BLOCKER test helper missing target_daemon fixed 542f270de; F2 MINOR pre-existing doc adjacency declined) |

## Declined review findings

M1 review A round 1 (opus): F1 (tenant scope), F2 (own-prefix refs on every tool), F3 (local get_session qualified) fixed. F4 (differing not_found texts) and F5 (rows concatenated, not merge_lists) MINOR, left: the texts differ only in an error message, and arrival order is sorted by daemon id.

Tasks review round 1 (opus): F1-F6 fixed. M1 stays whole (18 tasks, over the size rule): foundation (wire, relay, serve, gateway) has no observable split; the act-half refactor moved to M4 (T038) to shrink it. Analyze C1 (daemon name in prompt text, T027/T028), I1, I2, G1, A1 fixed.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. M1 finished: tests green on the rebased tree (core main, daemon lib mcp, mcp/mcp_cross_session/mcp_read_latency/mcp_peer); PR opened, full gate left to CI.

## Open escalation

None.

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
