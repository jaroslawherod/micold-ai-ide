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
- **Phase**: spec
- **Next step**: clarify unit: resolve the 2 [NEEDS CLARIFICATION] markers in spec.md (opt-out default; hide worktrees too)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #… | Design | open / merged | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T018 | full | … | #… | pending / in-progress / in-review / ci / merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec review | 1 | spec | pending | 40beaf881f7db09ee52840ff7105876eda28c273:b7a7f81b6677452b108c125e0d2a6a1a48823227 | pending |
| Spec review | 1 | spec | 4e6a63754efcf58f5e1eee4bfa05c37b2f782165 | 40beaf881f7db09ee52840ff7105876eda28c273:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 3 MAJOR (fixed) |
| Spec review | 2 | spec | 4e6a63754efcf58f5e1eee4bfa05c37b2f782165 | 457e4a98306395e7faa1b22e6a06deb9309ae877:291fcbac3966fd7a3c600ddb781d9450b1322c97 | CLEAN (2 MINOR fixed, prose only) |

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
