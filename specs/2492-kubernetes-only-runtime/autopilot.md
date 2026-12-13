# Autopilot ledger — #2492 kubernetes-only-runtime

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 2492 — issue #2492 "Kubernetes is the only runtime: remove the container sandbox, SSH daemons, sidecar and local modes"; labels: none (in-progress, flow:feature set by issue.sh start)
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2492
- **Worktree branch**: chore/2492_kubernetes-is-the-only-runtime-remove-the
- **Started**: 2026-12-13
- **Phase**: clarify
- **Next step**: plan unit. Open: Q4 (#2459/#2457 depend or take over), owner will send; first removal milestone waits for #2502 merge (FR-016)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| none | Design PR opens after plan and tasks | - | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| 1 | clarify | kube/ removed or kept | Remove if unused, K2 moved out first; checked no other caller | user | spec.md Clarifications Q1 |
| 2 | clarify | retired settings keys | Migration removes them, then support dropped: start-up fails naming key and migration (FR-018) | user | Q2 |
| 3 | clarify | constitution | Separate issue #2502; first removal milestone waits for it (FR-016, A6) | user | Q3 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec | 1 | spec.md | 0e5ea9ee9 | 746b120:0e5ea9ee9 | CHANGES: 1 BLOCKER, 1 MAJOR (fixed) |
| Spec | 2 | fix diff | 96c616ef5 | 6b363f2:96c616e | CLEAN (2 MINOR fixed, prose only) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.
