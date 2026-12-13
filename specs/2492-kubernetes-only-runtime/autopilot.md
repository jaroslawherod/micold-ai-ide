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
- **Phase**: plan
- **Next step**: tasks unit. Gates in plan: G1 = #2502 merged (before M4); G2 = settings migration released (before M6); K2 moves M1 before removals M5+; CI baseline M0, after M13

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
| 4 | plan | #2459/#2457 | Take over ("yes take over"): FR-006, FR-019, A2, M5 | user | spec.md Q4 |
| 3 | clarify | constitution | Separate issue #2502; first removal milestone waits for it (FR-016, A6) | user | Q3 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec | 1 | spec.md | 0e5ea9ee9 | 746b120:0e5ea9ee9 | CHANGES: 1 BLOCKER, 1 MAJOR (fixed) |
| Spec | 2 | fix diff | 96c616ef5 | 6b363f2:96c616e | CLEAN (2 MINOR fixed, prose only) |
| Plan | 1 | plan, research, data-model, contracts | 960753dae+ | 72c4664:58853c4 | CHANGES: 5 MAJOR (fixed) |
| Plan | 2 | fix diff | 8ca34c6 | f39888b:8ca34c6 | CLEAN (3 nits fixed, prose only) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.
