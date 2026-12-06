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
- **Next step**: run the round-1 spec review (opus, rubrics/spec.md; not run by the spec unit), then the clarify unit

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
| D2 | spec | Kind when params given | Structured; #2225 owns the no-param default | agent-resolved | spec.md FR-006, FR-012 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|

| Spec review | 1 | spec | - | c4334116948f02a08fc1ead6c444d360af2101a5:4b5a7ef8ec88fee8e94b58364a4bb7c99e597b63 | NOT RUN: the unit has no Agent tool; the orchestrator dispatches it (opus, rubrics/spec.md) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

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

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
