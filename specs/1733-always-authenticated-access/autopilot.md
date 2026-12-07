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
- **Phase**: plan
- **Next step**: plan review round 2 (orchestrator runs it, scoped), then tasks unit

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
| Spec | 1 | spec.md | 3a0178ecd | ea3ed8cf6580da2f153107faa9f3e955e387ca39:3a0178ecd0da18731a3dcb14bd90db3aebe05cf9 | CHANGES (opus, run by orchestrator): F1 MAJOR invite model vs store, F2 MAJOR replay revocation scope/grace, F3 MAJOR bootstrap reset contradiction, F4 MINOR unnumbered limits, F5 MINOR #1951 split/SC-007/checklist. All fixed (F1 option a, family-only no grace, offline reset only while no owner); round 2 scoped re-review pending |
| spec | 2 | design | da07954cbac75dc5fd05c8a5fbf7504313bf6bc5 | round 2 (sonnet, scoped) 283b7d9e8dcb26bf07d6709689e7682745359eb1:da07954cbac75dc5fd05c8a5fbf7504313bf6bc5 | CLEAN (two MINORs fixed in the clarify unit) |
| Plan | 1 | plan.md research.md data-model.md contracts/ | ac7c14db7 | 7f428e1a60fe215abb788e485e9c6e76b9f94169:ac7c14db798af71510c73214c527c9595e72f582 | CHANGES (opus, run by orchestrator): F1-F5 MAJOR (redeem-before-check, local link without owner, M1 client frame, last-owner race, bootstrap log vs scan), F6-F8 MINOR. All fixed in plan unit part 2; scoped round 2 pending |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None yet.
