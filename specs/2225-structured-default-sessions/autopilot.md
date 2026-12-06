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
- **Phase**: spec
- **Next step**: spec review round 1 (not run by the spec unit: no Agent tool in its context; snapshot e818c8d6fa0a054af5b252a507bc93a7c87b3bd9:4b5a7ef8ec88fee8e94b58364a4bb7c99e597b63), then clarify

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Non-Claude CLIs with no kind? | terminal; explicit structured refused | agent-resolved | specs/938-structured-session-mode FR-003 |
| D2 | spec | Hide Terminal where? | web picker only; desktop keeps explicit choice | agent-resolved | issue #2225 owner comment "structured only for now" |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|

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
