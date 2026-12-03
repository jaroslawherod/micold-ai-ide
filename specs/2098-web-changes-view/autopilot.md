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
- **Phase**: plan
- **Next step**: plan review (fresh-context, rubrics/plan.md), then tasks unit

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

plan round 1: CHANGES (F1-F3 MAJOR, F4-F6 MINOR), all fixed in plan artifacts; snapshot 0247df5001c0b21fc77b16ea5e18f941cba753ed:6b33344ddca672d18713223775b33d4788ddde55

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec A | 1 | spec | f5d369d8603c89ebc21ac52f80a0b5b1ea3f48e8 | 021ebb5670f2be1f1bfff2cad641c67ccfa866f4:f5d369d8603c89ebc21ac52f80a0b5b1ea3f48e8 | CHANGES: 3 MAJOR (M5 overlap, file cap, PR badge state) + 3 MINOR; all fixed |
| Spec A | 2 | spec (scoped f5d369d86..9568122366, sonnet) | 9568122366 | - | CLEAN; round-1 F1-F6 fixed; 2 MINOR applied (FR-004a counts, FR-007 badge state) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

For the orchestrator: update the #2061 M5 inventory (specs/2061-web-desktop-parity spec.md:265, FR-040, plan) so M5 no longer lists the changed-file list and per-file diff; they ship in #2098. Scoped sonnet re-review of round 1 fixes pending. Cloud overrides: no mise (use scripts/gate.sh), gh via `gh api` REST, merge main in never rebase, web diff-coverage 80%, check latest dep versions.
