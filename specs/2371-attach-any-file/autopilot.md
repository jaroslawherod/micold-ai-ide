# Autopilot ledger — #2371 attach-any-file

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 2371 (issue #2371 "Web client composer: allow attaching files other than images", scope verbatim in the GitHub issue); labels: enhancement, in-progress, flow:feature
- **Kind**: feature
- **Supervised**: yes
- **Effort**: default
- **Issue**: #2371
- **Worktree branch**: feat/2371_web-client-composer-allow-attaching-files-other
- **Started**: 2026-12-11
- **Phase**: spec
- **Next step**: clarify unit: resolve the 3 [NEEDS CLARIFICATION] markers in spec.md (FR-005, FR-006, FR-010)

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
| Spec | 1 | spec.md | (see commit) | 0e98a6e2d3617cbf77fd36a9eb9cc2dcedb86225:11ac7dc2ab6c82e43c357f0e7600fb42b8652d97 | CHANGES: 3 MAJOR (frame cap vs limits, sandbox, SC-005), all fixed; MINORs fixed; fixes checked against the findings, no round 2 (wording and clarify options only) |
| Spec | 1 | spec.md | 06a51e5c9c57a85b97664fb9334490f308d0bf6d | 13a9d6b844cfec365c643678c30beccd200b338e:11ac7dc2ab6c82e43c357f0e7600fb42b8652d97 | CHANGES fixed |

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
