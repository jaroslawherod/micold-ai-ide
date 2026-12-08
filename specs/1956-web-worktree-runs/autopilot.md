# Autopilot ledger — #1956 web-worktree-runs

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1956 (feat: web client sandbox status, session history and parallel runs; narrowed in spec). labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #1956
- **Worktree branch**: feat/1956_triage-web-pr-jira-usage
- **Started**: 2026-12-08
- **Phase**: spec
- **Next step**: clarify unit: resolve FR-007 marker (placement of the Runs view)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| none yet | Design | - | - |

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
|---|---|---|---|---|---|
| Review A spec | 1 | spec | 23d03f0cc | 735b59b21f5d7872508840025b5062dbdfd2597c:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 3 MAJOR, 2 MINOR; all fixed in spec (scope restated vs Overview card, browser parity and race edge cases, FR-007 badge-only navigation); not re-reviewed, requirement wording only |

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

- Sandbox status in the web client: the daemon exposes no sandbox state; needs a daemon contract first (own issue).
- Provider-store session history: only reachable via the MCP tool list_resumable_sessions; needs a daemon wire message (own issue).

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
