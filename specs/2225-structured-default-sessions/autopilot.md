# Autopilot ledger — #2225 structured-default-sessions

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "every sessions should start in structured mode" / "also the one that are started by mcp"; labels: bug, enhancement, flow:feature, in-progress
- **Kind**: feature (switched from bugfix)
- **Effort**: default
- **Supervised**: no
- **Issue**: #2225
- **Worktree branch**: claude/project-thread-qhnep7
- **Started**: 2026-12-06
- **Phase**: design-pr
- **Next step**: orchestrator reviews tasks.md, merges design PR; then M1

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2228 | design | open (draft) | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T013, T009a | full | web and client-API Claude sessions start structured (Auto); no dialog checkbox | — | pending |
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
| D9 | spec | Edge cases? | concurrency, browser, Out of Scope added; US3 s3 dropped | orchestrator | round-1 finding 6 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| spec | 1 | spec.md | e818c8d6 | e818c8d6:4b5a7ef8 | changes requested (3 HIGH, 2 MED, 2 LOW); all applied |
| spec | 2 | spec.md | (fix) | n/a | passed-with-fixes (0 HIGH, 2 MED, 4 LOW); all applied; orchestrator accepts, no round 3 |
| plan | 1 | plan.md, research.md, data-model.md, quickstart.md, contracts | (pre-fix) | n/a | changes requested (3 HIGH, 4 MED, 4 LOW); all applied (1 per D11, 10 per D12; 9: pseudo check dropped, none exists) |
| plan | 2 | plan fix diff | 8e758c18 | n/a | passed-with-fixes (3 MED); all applied per D13; orchestrator accepts, no round 3 |
| tasks | 1 | tasks.md | n/a | n/a | tasks review r1: CHANGES, fixes applied, no round 3 (orchestrator) |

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
