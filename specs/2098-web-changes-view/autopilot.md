# Autopilot ledger — #2098 web-changes-view

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2098 "Web client: check a repository's git changes" (M1 backend: two read requests on daemon and orchestrator WS API reusing micold-core::review; M2 web client Changes view, en+pl, jest and e2e). labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2098
- **Worktree branch**: claude/project-thread-az58fd
- **Started**: 2026-12-03
- **Phase**: spec
- **Next step**: clarify unit: answer the one [NEEDS CLARIFICATION] in spec.md (toggles)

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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

Spec review (rubrics/spec.md, opus) NOT run: unit had no Agent tool; orchestrator should dispatch it. Cloud overrides: no mise (use scripts/gate.sh), gh via `gh api` REST, merge main in never rebase, web diff-coverage 80%, check latest dep versions.
