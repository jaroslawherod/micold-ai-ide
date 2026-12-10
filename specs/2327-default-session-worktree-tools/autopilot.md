# Autopilot ledger — #2327 default-session-worktree-tools

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: #2327 Constitution: let a Default (project-root) session rename and delete worktrees through the tool server; labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2327
- **Worktree branch**: feat/2327_constitution-let-a-default-project-root-session
- **Started**: 2026-12-10
- **Phase**: plan
- **Next step**: tasks unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

- Clarify round 1 (2026-12-10): both markers agent-resolved from the repo, no requirement added, so the unit ends. FR-016: a Default session may rename/delete every worktree of the project (its scope is the whole project; no parent-based restriction), delete dialog as safeguard. Rename: no dialog, as for worktree callers (policy.rs `decide`; issue keeps confirmation for delete only).

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 47b388606ddc238af60c75104bca280e28555def | d6de0996c07fabe471795651fffd1f353e110d18:47b388606ddc238af60c75104bca280e28555def | CHANGES: 4 MAJOR, 3 MINOR (all fixed) |
| Spec | 2 | spec.md | 6c691be38895b729fce01024bce5dafedacb6504 | 60adb0fb80f92abca93a373f5c8449dcc2ebe3ab:564b1fbb374ec85c157a9f52a58cb8d781ca5572 | CLEAN: 2 MINOR (fixed, prose only) |
| Plan | 1 | plan, research, data-model, contracts, quickstart | 01b8b4f26eafadd3cbe91211fb44c90edd76a2ca | 687a0c0f35a0e23395874dcd9caaa860a9550109:ec0852d0ad6ca80962f51afe60e6cee1571de9d7 | CHANGES: 2 MAJOR, 2 MINOR (all fixed) |
| Plan | 2 | fix diff | 01b8b4f26eafadd3cbe91211fb44c90edd76a2ca | 19b37912b5911796d9eee50c4c7836b5e6b0e633:01b8b4f26eafadd3cbe91211fb44c90edd76a2ca | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done
