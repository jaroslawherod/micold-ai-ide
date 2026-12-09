# Autopilot ledger — #2286 orchestrator-bots-m1-depth

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Epic #2286, milestone M1 only ("depth and roles in the daemon"), chosen by the user:
  setting `orchestrator.max_depth` (default 3, hard maximum 4); creation of a worktree or session
  whose parent chain would exceed it is refused with a clear reason; `neighbourhood` reports `depth`
  and `role` (bot, lead, worker); test: in-process daemon test for the refusal and for
  neighbourhood. M0 and M2 to M6 out of scope. labels: enhancement, effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #2286
- **Worktree branch**: feat/2286_epic-orchestrator-bots-top-level-sessions-that
- **Started**: 2026-12-09
- **Phase**: spec
- **Next step**: clarify unit: resolve the FR-001 marker (setting name and place).

Note: the branch carries the M0 commits of PR #2287 (open, branch feat/2286-orchestrator-bot-skill,
not this run's), rebased onto origin/main on 2026-12-09. The design PR must not open until #2287
merges, or must be based so it does not re-ship those commits.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Role meaning | positional: bot depth 0, worker at max, lead between ("may create children") | agent-resolved | spec.md#Assumptions |
| D2 | spec | Does the limit bind the user's own app actions? | no, agent tools only | agent-resolved | spec.md#Assumptions |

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

- `.orchestrator/` (the M0 bot ledger, untracked, not this run's) made the worktree dirty, so
  `branch-start.sh` refused; the rebase onto origin/main was run by hand instead.
