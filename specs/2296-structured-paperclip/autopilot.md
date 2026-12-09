# Autopilot ledger — #2296 structured-paperclip

- **Input**: "redesign structured mode to be more user friendly make it look more like paperclip"; labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2296
- **Worktree branch**: claude/project-thread-v88w7g
- **Started**: 2026-12-09
- **Phase**: plan
- **Next step**: plan review (fresh opus reviewer, rubrics/plan.md), then tasks unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec review | 1 | spec.md (rev 2: composer, A6/A7) | - | 23d84c208c2b6c8e2efa353fef5d781eccf373f1:e7db61f77c1194c0ed331536ac26c46582583d17 | CHANGES (F1-F4: checklist tick, send options named, FR-005 wording, assumptions ordered); fixed, prose only |
| Plan review | 1 | plan.md, research.md, data-model.md, contracts/client-ui.md | - | - | NOT RUN: unit has no Agent tool; orchestrator dispatches (opus, rubrics/plan.md) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Cloud: preflight failed (no mise, gh GraphQL refused); `scripts/gate.sh` and `gh api` REST only.
- Mockups are static HTML (no node_modules, mock export not built); `mockups/current.html` is drawn from the code, not a screenshot of the app.
