# Autopilot ledger — #1734 roles-audit-log

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: issue #1734 "feat: roles owner/operator/viewer, user management, append-only audit log" (scope verbatim in the issue); labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1734
- **Worktree branch**: feat/1734_triage-roles-audit-log
- **Started**: 2026-12-08
- **Phase**: tasks
- **Next step**: M1 implementation (after design PR merges)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2289 | Design | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T010 | full | Role decision for every request (MVP) | | pending |
| M2 | T011–T018, T021 | full | One audit entry before every changing action | | pending |
| M3 | T019–T020 | full | Self-audited kinds append before the change | | pending |
| M4 | T022–T028 | full | Owner reads the audit log | | pending |
| M5 | T029–T030 | full | Downgrade and expiry on open sockets | | pending |
| M6 | T031–T033 | full | Append-only guarantee and MCP actor convention | | pending |

## Decisions

- Tasks: analyze F1 resolved by having the gate skip SelfAudited kinds in M2 (they keep their single entry), M3 reorders them. Spec reworded (FR-004 owner-read exception, US2 sc.3, clarification ref). Polish has no code; left to the close unit.

- Plan: FR-009 became documented operator SQL + Postgres test (orchestrator has one pool, no runtime role); spec reworded. Token/upstream/project inner audit appends move to the gate (research D2, accepted detail loss); tasks must update #2126 tests and docs, and verify the 7 self-audited kinds append before the change.

- Clarify round 1: FR-009 trigger-only guarantee with revoke migration when a separate runtime role exists; FR-011 actor `session:<id>`. Both agent-resolved, no requirement added; unit ends.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | e64a7535608adaa481558e61a235043a2e2a35ff:b7a7f81b6677452b108c125e0d2a6a1a48823227 | same | CHANGES: 3 MAJOR, fixed (FR-012, FR-003/SC-003 reworded, audit unit defined, SC-005 bound); fixed |
| Spec | 2 | fix diff | same | same | CLEAN (2 MINOR fixed, prose only) |
| Plan | 1 | plan.md research.md data-model.md contracts quickstart.md | 911f76ab:81a9d70e | same | CHANGES: 4 MAJOR (self-audit order, uneven entries, FR-009 vs one pool, no per-kind table), fixed |
| Plan | 2 | fix diff | 8d907c08:81a9d70e | same | CHANGES: 2 MAJOR (spec FR-009 reworded + clarification; upstream detail loss recorded as accepted, tasks to update #2126 tests/docs), 3 MINOR fixed; prose/artifact fixes, no round 3 needed |
| Tasks | 1 | tasks.md | 34a60e5cea41b91b47d436fddbca6d0a5f44b198 | 06a5e64d:c5af68d1 | CHANGES: 4 MAJOR (actor test, inner unit tests, D7 wiring test, ws_roles row), fixed |
| Tasks | 2 | fix diff | 34a60e5cea41b91b47d436fddbca6d0a5f44b198 | 06a5e64d:c5af68d1 | CLEAN |
| Design | 1 | 2289 | 08d8fc6a1d385aa1ed461e8dbb8cf1ccf49f190d | 06a5e64d:c5af68d1 | CLEAN (tasks round 2 CLEAN at 34a60e5; only ledger commits since; spec/plan rounds recorded above) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

M1 is rebased onto origin/main (2 conflict-free fixes: classify.rs sample row + ws_roles row for `delete_project`), reviewed (A: CLEAN, 3 MINOR; B: only Verify starved on the build lock, Verify run by the unit: ws_roles/ws_audit pass), and committed locally, not pushed. The full `mise run gate` is red here for 48 environmental failures (process groups, file modes, git_credential/gh_shim, journald, autospawn) plus ws_review::an_unchanged_file_cannot_be_marked... and ws_review_pr::a_comment_is_anchored... (daemon `send_review` path, untouched by this diff; not compared against main). The push hook needs a green gate or a recorded tree; recording the tree was denied by the permission classifier. Needs the user: allow pushing with CI as the gate (`Local gate: scoped only, full gate left to CI`), or run the gate on a host where those tests pass.

## Follow-ups not done

- Dependencies: #1733 and #1732 closed (merged); #1727 open, MCP audit deferred.
