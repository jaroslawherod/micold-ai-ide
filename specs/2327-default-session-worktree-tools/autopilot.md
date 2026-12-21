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
- **Phase**: milestone M1
- **Next step**: M1 verify (tasks/verify.md step 1: scoped gate + review A)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2347 | design | merged | f419ec1fde5f782a7ae04fe9f1f758c3d9e4bcb8 |
| #2348 | M1 | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T028 | full | A project-root session renames and deletes worktrees through the tool server (delete after the dialog); constitution 3.1.0 and user guide say so | #2348 | PR open |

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
| Tasks | 1 | design | 35474a830f8479f279e5f1b0f908d80043cccf73 | a6f16136400eff1900f543ef4366d04e6de3af2f:3a861cc61ac1bfb44d3af640861a84d47078f455 | CHANGES: 1 MAJOR, 2 MINOR (all fixed; plan D3 test 3 corrected: fixture sessions are not live until started) |
| Tasks | 2 | design | 03c2421841210a9e449d938a11a47057de3705f6 | a11f975934ea24d2fc4bdbdbaccd20019054b85c:6cd5aa6ad0476483a537c8fba9e0ca4f61d8e041 | CLEAN: 1 MINOR (fixed, prose only) |
| Tasks | 3 | design | a8dcbdf305150bc043aea231055a4a0a52ecc2d1 | b02d2d1c987eaf311076d6d10538ceb27ebfa454:a8dcbdf305150bc043aea231055a4a0a52ecc2d1 | CLEAN (full round after rebase onto c3b204eca; replay only, plan/tasks fit main) |
| Review A (code-review high) | 1 | M1 | 20a13724a06e8d1e0717a8161da9e3f8be3a4559 | 9afd543fb9ffd34e9098c81ff52f7e6d321fa96f:da5f2f6085a30d51a2042d17c8490283ee31c9e9 | CHANGES: 1 MAJOR, 3 MINOR (all fixed) |
| Review A (code-review high) | 2 | M1 | 8114154d1434258eb0f0cec0145fac16ace966fa | c3011a68ee70852c3a90539f7283d412a4e170a7:20a13724a06e8d1e0717a8161da9e3f8be3a4559 | MINOR-ONLY: 4 MINOR (3 fixed; 1 declined: exact-phrase guard is enough) |
| Review B (conformance, sonnet) | 1 | M1 | 8114154d1434258eb0f0cec0145fac16ace966fa | c3011a68ee70852c3a90539f7283d412a4e170a7:20a13724a06e8d1e0717a8161da9e3f8be3a4559 | CLEAN: 1 MINOR (plan-drift MISSING x3, recorded in drift-M1.md) |
| Review A (code-review high) | 3 | M1 | 69299c2853e1c1c23587379477cb0ee488eec429 | 03e2409d675371e39c14fe5116ff74140bdfbd58:323198bc5ecf8d712d282334640be7d130cd97fe | CLEAN: diff since 8114154d1 is drift-M1.md (prose only, checked) and the ledger |
| Review B (conformance, sonnet) | 2 | M1 | 69299c2853e1c1c23587379477cb0ee488eec429 | 03e2409d675371e39c14fe5116ff74140bdfbd58:323198bc5ecf8d712d282334640be7d130cd97fe | CLEAN: drift-M1.md records B's MINOR (prose only, checked); rest is ledger |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 implement done: T001–T028 ticked, committed in three commits (US1, US2, US3) on top of origin/main
f419ec1fd; nothing pushed, no PR yet. Red/green evidence in specs/2327-default-session-worktree-tools/tdd/cycle-log.md
(no tdd/test-list.md exists; tasks.md's own red steps T011/T018/T023 were the loop).
Next: tasks/verify.md from step 1 (scoped gate detached + review A `high` on origin/main...HEAD), then review B
(sonnet, conformance rubric), visual pass not needed (no UI change), full gate (`unset GH_TOKEN GITHUB_TOKEN` in the
same Bash call), then pr.md (milestone PR, title `feat(2327): ... (#2327)`).
Notes for the reviewers/PR body: (1) `an_accepted_self_delete_is_audited_...` in mcp_audit_log.rs shared caller sid(76)
with another test on main and failed every run; it now uses sid(78) (assertions unchanged). (2) `mise run test-core`
baseline had 2 failures in micold-core process::tests (process-group kill) when launched under setsid; unrelated
to this diff, re-check them in the gate. (3) `Caller::is_default` in policy.rs now has no caller; kept (pub API).
Open findings: none yet.

## Open escalation

None.

## Follow-ups not done
