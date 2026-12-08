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
- **Phase**: plan
- **Next step**: tasks unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

- Plan: FR-009 became documented operator SQL + Postgres test (orchestrator has one pool, no runtime role); spec reworded. Token/upstream/project inner audit appends move to the gate (research D2, accepted detail loss); tasks must update #2126 tests and docs, and verify the 7 self-audited kinds append before the change.

- Clarify round 1: FR-009 trigger-only guarantee with revoke migration when a separate runtime role exists; FR-011 actor `session:<id>`. Both agent-resolved, no requirement added; unit ends.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec | 1 | spec.md | e64a7535608adaa481558e61a235043a2e2a35ff:b7a7f81b6677452b108c125e0d2a6a1a48823227 | same | CHANGES: 3 MAJOR, fixed (FR-012, FR-003/SC-003 reworded, audit unit defined, SC-005 bound); fixed |
| Spec | 2 | fix diff | same | same | CLEAN (2 MINOR fixed, prose only) |
| Plan | 1 | plan.md research.md data-model.md contracts quickstart.md | 911f76ab:81a9d70e | same | CHANGES: 4 MAJOR (self-audit order, uneven entries, FR-009 vs one pool, no per-kind table), fixed |
| Plan | 2 | fix diff | 8d907c08:81a9d70e | same | CHANGES: 2 MAJOR (spec FR-009 reworded + clarification; upstream detail loss recorded as accepted, tasks to update #2126 tests/docs), 3 MINOR fixed; prose/artifact fixes, no round 3 needed |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Dependencies: #1733 and #1732 closed (merged); #1727 open, MCP audit deferred.
