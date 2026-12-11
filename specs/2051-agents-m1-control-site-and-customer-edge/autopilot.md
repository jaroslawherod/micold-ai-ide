# Autopilot ledger — #2051 agents-m1-control-site-and-customer-edge

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2051 "Agents M1: Control site and customer edge" (body in the run prompt; part of #2046). labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #2051
- **Worktree branch**: feat/2051_agents-m1-control-site-and-customer-edge
- **Started**: 2026-12-11
- **Phase**: plan
- **Next step**: tasks unit (plan reviewed, 3 rounds, CLEAN)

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
| Review B M1 | 1 | M1 | <git rev-parse HEAD, 40 hex> | <review-snapshot.sh tree:head> | CHANGES: 2 MAJOR |
| Spec review | 1 | spec | 57cec5d4fa08c417568f7de4cf4cde2533e3f42d | 6bc706ec60b39bd755813eeebc96514c68ad86af:7b222c32a92daa24ea680f617b8217018c7f3b71 | CHANGES: 2 MAJOR fixed, prose only (F1 scope, F2 folded into FR-012) |
| plan | 3 | design | 8acea3fdc580a1836d92e14b51055dd4d0738a51 | a64edf6a972517de0b2a4ce6e6896f56861dab44:5ce086627a93354703737698a2e2b6408c570625 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.

- Plan review: round 1 opus CHANGES (3 MAJOR), round 2 sonnet CHANGES (2 MAJOR), round 3 sonnet CLEAN; all fixed. Snapshot a64edf6a:5ce08662.
