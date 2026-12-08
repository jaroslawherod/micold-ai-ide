# Autopilot ledger — #1738 lifecycle-authz-audit

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: `/speckit-autopilot #1738`; labels: flow:feature, effort:low, in-progress
- **Kind**: feature
- **Effort**: low
- **Supervised**: no
- **Issue**: #1738
- **Worktree branch**: feat/1738_triage-web-lifecycle
- **Started**: 2026-12-08
- **Phase**: spec
- **Next step**: clarify unit

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Which role may create/start/stop? | Operator and owner; viewer refused | agent-resolved | specs/orchestrator/spec.md FR-019; Role docs in crates/micold-core/src/orchestrator/auth.rs |
| D2 | spec | Which outcomes are audited? | ok, refused, failed; audit failure logged, never undoes the command | agent-resolved | specs/orchestrator/spec.md FR-020; specs/1722-rn-client-k8s/spec.md FR-020; tokens.rs audit() precedent |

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

- The client API has no delete-worktree or delete-session request; when one is added it needs a
  lifecycle rule (spec FR-004).
