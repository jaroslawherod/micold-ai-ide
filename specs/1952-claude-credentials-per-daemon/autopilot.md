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
- **Phase**: spec
- **Next step**: clarify unit: resolve the 2 [NEEDS CLARIFICATION] markers in spec.md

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
|---|---|---|---|---|---|
| Spec | 1 | spec.md | b7a7f81b6677452b108c125e0d2a6a1a48823227 | 1431f67753d48c1ea7632af18bde2428e371682f:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 3 MAJOR, fixed |
| Spec | 2 | fix diff | b7a7f81b6677452b108c125e0d2a6a1a48823227 | same | CLEAN (2 MINOR fixed, prose only) |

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
