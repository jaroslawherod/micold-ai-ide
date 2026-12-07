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
- **Next step**: orchestrator runs the round-2 scoped re-review (sonnet) of the round-1 fix diff, then the clarify unit resolves FR-018 (account linking)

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
| Spec | 1 | spec.md | 3a0178ecd | ea3ed8cf6580da2f153107faa9f3e955e387ca39:3a0178ecd0da18731a3dcb14bd90db3aebe05cf9 | CHANGES (opus, run by orchestrator): F1 MAJOR invite model vs store, F2 MAJOR replay revocation scope/grace, F3 MAJOR bootstrap reset contradiction, F4 MINOR unnumbered limits, F5 MINOR #1951 split/SC-007/checklist. All fixed (F1 option a, family-only no grace, offline reset only while no owner); round 2 scoped re-review pending |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None yet.
