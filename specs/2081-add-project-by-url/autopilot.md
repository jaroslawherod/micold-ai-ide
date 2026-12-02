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
- **Phase**: spec
- **Next step**: clarify unit: answer the two [NEEDS CLARIFICATION] markers in spec.md (defaults given), then plan. Cloud thread: gate via scripts/gate.sh, gh api only, merge main, never force-push. Reuse repo_clone.rs and ClientMsg::RepoClone; M4c GitHub credential code not yet on main.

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
| Review B M1 | 1 | M1 | <git rev-parse HEAD, 40 hex> | <review-snapshot.sh tree:head> | CHANGES: 2 MAJOR |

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

- Spec review (rubrics/spec.md, Opus round 1) NOT run: the Agent tool was unavailable in this unit. The orchestrator must dispatch it (snapshot 080793ce:5d0292a7 at spec creation).

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
