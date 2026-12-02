# Autopilot ledger — #2081 add-project-by-url

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "make it possible that I will simply pass the repository url at github and that will be automatically cloned by orchiestrator or daemon" (labels: enhancement, flow:feature, in-progress)
- **Kind**: feature
- **Effort**: default (user asked low effort, 2-3 milestones)
- **Supervised**: no
- **Issue**: #2081
- **Worktree branch**: claude/project-thread-v3xuxa
- **Started**: 2026-12-02
- **Phase**: tasks
- **Next step**: orchestrator dispatches the tasks review (rubrics/tasks.md) and speckit-analyze on the design PR; then M1. Cloud thread: gate via scripts/gate.sh, gh api only, merge main, never force-push.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2083 | Design | open | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T019 | full | daemon, wire and API clone by URL | - | pending |
| M2 | T020–T026 | full | web client, translations, user guide | - | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec | 1 | spec.md | 165f84b12 | 080793ce:5d0292a7 | CHANGES: 6 findings, all applied (F1-F6, coordinator decisions); round 1 fixes applied |
| Plan | 1 | plan.md, research.md, data-model.md, contracts | f3398dab6 | - | CHANGES: 5 findings, all applied |
| Spec | 2 | fix diff | 3d71f2627 | - | CHANGES (wording only), applied; approved after these fixes |
| Tasks | 1 | tasks.md | 9b46333ee | - | CHANGES: 6 findings (F1-F6), all applied |
| Plan | 2 | plan wording fixes | c26281525 | - | APPROVE after wording fixes |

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
