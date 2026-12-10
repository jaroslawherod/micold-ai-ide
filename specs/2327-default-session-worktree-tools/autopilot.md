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
- **Phase**: clarify
- **Next step**: plan unit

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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done
