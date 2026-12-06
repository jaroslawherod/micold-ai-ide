# Autopilot ledger — #2225 structured-default-sessions

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "every sessions should start in structured mode" / "also the one that are started by mcp"; labels: bug, enhancement, flow:feature, in-progress
- **Kind**: feature (switched from bugfix)
- **Effort**: default
- **Supervised**: no
- **Issue**: #2225
- **Worktree branch**: claude/project-thread-wa127u
- **Started**: 2026-12-06
- **Phase**: milestone-pr
- **Next step**: orchestrator: fresh-context diff review of M1 (this unit has no Agent tool), CI, merge; then M2

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2228 | design | merged | bacdd38 |
| #2229 | M1 | open (draft); CI red on 441a848 (pseudo e2e checked the removed checkbox; kind probe created terminal sessions without `structured: false`), fixed | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T013, T009a, T020 | full | web and client-API Claude sessions start structured (Auto); no dialog checkbox | #2229 | gate passed; review pending |
| M2 | T014–T020 | full | MCP and work-order sessions start structured; restore keeps kind | — | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Non-Claude CLIs with no kind? | terminal; explicit structured refused | agent-resolved | specs/938-structured-session-mode FR-003 |
| D2 | spec | (dropped: desktop is gone) | — | orchestrator | round-1 finding 1 |
| D3 | spec | Web kinds? | plain-shell `terminal` stays; structured checkbox removed; terminal Claude only via API `structured:false` | orchestrator | round-1 finding 3 |
| D4 | spec | Wire shape? | `structured` optional: omitted => structured for Claude, false => terminal | orchestrator | round-1 finding 3 |
| D5 | spec | Where is the default? | core create paths (Catalog/State/ops); every caller listed | orchestrator | round-1 finding 2 |
| D6 | spec | MCP field? | optional `structured` on create_session/create_worktree, MUST | orchestrator | round-1 finding 4 |
| D7 | spec | Permission mode? | Auto, never Bypass | orchestrator | round-1 finding 5 |
| D8 | spec | Demo seed? | none found; removed, SC-001 = 9 | orchestrator | round-1 finding 2 |
| D10 | clarify | Clarify round 1 | no critical ambiguities; 2 agent-resolved | agent-resolved | spec.md#Clarifications |
| D11 | plan | Daemon wire for kind? | keep `kind: SessionKind`; orchestrator resolves; no `structured-default/1` | orchestrator | plan round-1 finding 1 |
| D12 | plan | Quickstart gate command? | `mise run gate` locally, `scripts/gate.sh` in cloud | orchestrator | plan round-1 finding 10 |
| D13 | plan | Plan round 2 (3 MED) | orchestrator worktrees send `session: None` (6b dropped; daemon work-order test kept); MCP e2e in `tokens` suite (only kind suite with a daemon); daemon-picked Auto supersedes #2206 FR-005, messages.rs doc updated | orchestrator | plan round-2 findings 1-3 |
| D14 | tasks | Milestones | US4 folded into M1 (same dialog change); US3 is one guard test, folded into M2; T021 (quickstart) left to close unit. speckit-analyze: C1 fixed by rewording spec FR-002(8)/US2 s6 to work-order session definitions; C2 T009a api-types; I1 plan file list; U1, C3, I3, A1, U2 applied. No fresh tasks reviewer: this unit has no Agent tool; orchestrator reviews before merge | unit | tasks.md |
| D15 | implement | M1 vs M2 split of the daemon-internal creates | ops::NewSession callers (MCP create_session, worktree/work-order session, run groups, review send) pass `Some(false)` in M1 so MCP/work-order behaviour is unchanged until M2 (T016/T017 wire the request flag); M2 must decide run groups and review send (not among FR-002's 8 entry points) | unit | full test run: 40+ MCP/review/run-group tests assume terminal |
| D16 | implement | Non-boolean `structured` on client API | refused as the API's `malformed` error (existing serde path), not `bad_request` | unit | ws_structured.rs |
| D17 | implement | Where T007 tests live | in tests/structured_default.rs beside T003 (same harness), not codex_opencode_start.rs | unit | crates/micold-daemon/tests/structured_default.rs |
| D18 | implement | Real-stack e2e | apps/client/e2e/stack/structured-default.spec.ts (stack, not mock): FAB, shortcut, pl; red on the pre-change daemon (3 failed, no transcript), green after; issue-worktree path covered by promptPrefill unit test | unit | Playwright chromium (system Chrome) |
| D9 | spec | Edge cases? | concurrency, browser, Out of Scope added; US3 s3 dropped | orchestrator | round-1 finding 6 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| spec | 1 | spec.md | e818c8d6 | e818c8d6:4b5a7ef8 | changes requested (3 HIGH, 2 MED, 2 LOW); all applied |
| spec | 2 | spec.md | (fix) | n/a | passed-with-fixes (0 HIGH, 2 MED, 4 LOW); all applied; orchestrator accepts, no round 3 |
| plan | 1 | plan.md, research.md, data-model.md, quickstart.md, contracts | (pre-fix) | n/a | changes requested (3 HIGH, 4 MED, 4 LOW); all applied (1 per D11, 10 per D12; 9: pseudo check dropped, none exists) |
| plan | 2 | plan fix diff | 8e758c18 | n/a | passed-with-fixes (3 MED); all applied per D13; orchestrator accepts, no round 3 |
| tasks | 1 | tasks.md | n/a | n/a | tasks review r1: CHANGES, fixes applied, no round 3 (orchestrator) |
| M1 diff | — | M1 | — | — | not run: unit has no Agent tool; gate (cloud): fmt, clippy -D warnings, cargo test --workspace (nextest missing) green except root/env-only tests (5 root_only list + session_extras signed commit) and shell suites container-runtime, local-stack-kind (no container runtime); stack Playwright structured*.spec.ts chromium green, red on pre-change daemon |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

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

None.

M1 diff review (fresh, round 1): CLEAN. M2 must fix MED: catalog.rs `new_session_kind` picks Auto for `structured: None` with no Auto-capability fallback (comment claims one); and LOW: messages.rs ClientMsg permission_mode doc describes M2 behaviour.
