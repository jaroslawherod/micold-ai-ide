# Autopilot ledger — #2226 mcp-session-parameters

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: allow also mcp to select other session parameters like model, effort and permission mode; labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #2226
- **Worktree branch**: claude/project-thread-kkz7cd
- **Started**: 2026-12-06
- **Phase**: spec
- **Next step**: orchestrator runs spec review round 2 (sonnet, fix diff), then the clarify unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Bypass over MCP | Refused unless `confirm_bypass: true` (coordinator's safer option) | user (coordinator) | spec.md Clarifications |
| D2 | spec | Kind when params given | Structured; #2225 owns the no-param kind default only | agent-resolved | spec.md FR-006, FR-012 |
| D3 | spec | Mode when structured and none given | Auto (existing structured default), whether structured by #2225 or by a parameter | orchestrator | spec.md FR-011 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|

| Spec review | 1 | spec | - | c4334116948f02a08fc1ead6c444d360af2101a5:4b5a7ef8ec88fee8e94b58364a4bb7c99e597b63 | orchestrator-run (opus): 1 HIGH + 3 MEDIUM + 2 LOW, all fixed in spec.md (kind default vs Auto mode, terminal refusal dropped, FR-008/009 observable, create_worktree `start`, MCP-only edge, SC-001/004); effort levels verified against structured/effort.rs; round 2 by orchestrator |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

None.

## Follow-ups not done

None yet. Check #2225's work on main before plan: both touch MCP session creation kind.
