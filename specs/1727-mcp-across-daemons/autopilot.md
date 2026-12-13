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

## Declined review findings

M1 review A round 1 (opus): F1 (tenant scope), F2 (own-prefix refs on every tool), F3 (local get_session qualified) fixed. F4 (differing not_found texts) and F5 (rows concatenated, not merge_lists) MINOR, left: the texts differ only in an error message, and arrival order is sorted by daemon id.

Tasks review round 1 (opus): F1-F6 fixed. M1 stays whole (18 tasks, over the size rule): foundation (wire, relay, serve, gateway) has no observable split; the act-half refactor moved to M4 (T038) to shrink it. Analyze C1 (daemon name in prompt text, T027/T028), I1, I2, G1, A1 fixed.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 unit 4 (context cap hit). Branch squashed to ONE commit and rebased onto origin/main (local, unpushed, no PR). Protocol version is now 112 (main took 110, 111); version.rs, schema_hash.rs and protocol_roundtrip.rs conflicts resolved by hand.
- Done: T001-T018 all ticked; docs, drift-M1.md; review A round 1 (3 MAJOR fixed: tenant scope, own-prefix refs, local get_session qualified); review B round 1 (CHANGES: stale Verify log, T009 thin, drift: drift-M1.md written, T009 reworded; re-run Verify on final tree).
- In flight when stopped: `/tmp/u4/t7.log` (core `--test main`, daemon `--lib mcp`, daemon `--test mcp_peer mcp mcp_cross_session mcp_read_latency`); may be gone: rerun. Schema hash pin in `crates/micold-core/tests/schema_hash.rs` may need its hash updated after the rebase (run core main test).
- Full gate (`mise run gate`) on the pre-rebase tree failed only on env tests (process tree-kill, daemon spawn, gh/git_credential shims, idle_stop, ws_review send, structured_session): sandbox-related, not ours; the two of ours (plan_usage tests, sample order) were fixed. Clippy workspace was green. No green gate exists: per tasks/gate.md, run the scoped gate, then record the tree (`git rev-parse 'HEAD^{tree}' >> "$(git rev-parse --git-path autopilot-gate-ok)"`), push, say `Local gate: scoped only (full gate has sandbox-environment failures), left to CI` in the PR body.
- Next: verify tests above on the rebased tree, `scripts/autopilot/record-verdict.sh` for review A and B (B re-run not needed unless a fix of its own), push, open PR "feat(1727): sessions of every daemon of a project listed and read (#1727)", body ends `Refs #1727`. Left: ConfirmRequest.target_daemon/ConfirmTarget::Remote (M4); review MINORs F4, F5 declined (see Declined).

## Open escalation

None.

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
