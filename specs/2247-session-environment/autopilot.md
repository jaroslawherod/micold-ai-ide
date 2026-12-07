# Autopilot ledger — #2247 session-environment

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2247 "Sessions started in worktrees have no gh credentials, git identity, or autopilot tools"; labels: bug, in-progress, flow:feature
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2247
- **Worktree branch**: claude/project-thread-sdbhwh
- **Started**: 2026-12-07
- **Phase**: plan
- **Next step**: plan review round 1 (reviewer prompt in /tmp/scratch-2247/plan-r1-prompt.txt), then tasks unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Scope of #2247 | "Git identity + tools only"; token and issue reads stay with #2126 (US4 deferred P3) | jaro, confirmed on a decision card 2026-12-07 17:23Z | spec.md#Out of Scope |
| D2 | spec | Repo-level user.name/email vs project identity | Project identity always wins in the session (env overrides config), all four values, no config writes; no half-applied mix | unit (review F2, option a) | spec.md FR-002, Edge Cases |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | f278c0954e624b7d732bfb804e2267bc0064d947 | 6d3bc21b927c411ad1a1bb171ac929f77ab7a01f:471a1837de14edc0de2bca1cd993d527585c7975 | CHANGES (5 findings: 2 MAJOR fixed, 3 MINOR fixed) |
| Spec | 2 | spec.md | 5a6b572da7f2d3f757193466e29a40f2c6fd9f8e | 6e7a2c6dff8d96bf65b8955f36e1a20029d3c08b:f278c0954e624b7d732bfb804e2267bc0064d947 | CLEAN (2 MINOR fixed) |
| Plan | 1 | plan.md, research.md, data-model.md, contracts/, quickstart.md | 2e55c2fb908108325dfde41bfe7b662d75ec9229 | 576d0ab934456c9a59650730eca882342f0ea374:2e55c2fb908108325dfde41bfe7b662d75ec9229 | pending |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

Token and issue-read part of #2247: epic #2126.
