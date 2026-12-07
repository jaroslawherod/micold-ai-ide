# Autopilot ledger — #1733 always-authenticated-access

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1733 "feat: always-authenticated access — GitHub and Google sign-in, invites, bootstrap code, local access link" (child of epic #1722); labels: flow:feature, effort:high, in-progress
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1733
- **Worktree branch**: claude/project-thread-b73l5q
- **Started**: 2026-12-07
- **Phase**: spec
- **Next step**: dispatch the round-1 spec review (opus, rubrics/spec.md; the spec unit had no Agent tool, so it did not run), then the clarify unit resolves FR-018 (account linking)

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
| Spec | 1 | spec.md | - | 65c1d3d02260fe791286dbf5330207ff34a5ab11:b04efed2be2d9e92b6a846b74255c969b1868087 | NOT RUN (no Agent tool in unit) |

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
