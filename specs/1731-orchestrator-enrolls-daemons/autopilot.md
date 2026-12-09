# Autopilot ledger — #1731 orchestrator-enrolls-daemons

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 1731 — issue #1731 "feat: the app enrolls the daemons it manages (private key unreadable by sessions)"; labels: effort:high, flow:feature, in-progress
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1731
- **Worktree branch**: feat/1731_triage-app-enrolls-daemons
- **Started**: 2026-12-08
- **Phase**: tasks
- **Next step**: design PR merged, then M1

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2312 | design PR | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T011, T013–T015, T017, T018 | full | host provisioning: token minted, config + token delivered, spike and licence check recorded | | pending |
| M2 | T012, T016, T040 | full | delivered host daemon enrolls itself at start | | pending |
| M3 | T019–T026, T041–T043 | full | SSH, container, pod delivery | | pending |
| M4 | T027–T033 | full | sessions cannot read key/token (Landlock) | | pending |
| M5 | T034–T039 | light | Settings → Daemons form and state | | pending |

## Decisions

- Clarify round 1 (agent-resolved, spec.md Clarifications): FR-010 deliver-only (specs/orchestrator out of scope); FR-011 refuse `daemon_enrolled` until revoked; FR-012 placement in the request, nothing stored. No requirement added, so no further round.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 0e653b4ca8afcdd01dd67d0fc1a748ff72863994 | 84e350b67b252732094e4ba3f2c037e907972144:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 1 MAJOR (fixed) |
| Spec | 2 | fix diff | 0e653b4ca8afcdd01dd67d0fc1a748ff72863994 | 2ab18f449fb42d7c43e4251093ce9d8f15a7dd70:0e653b4ca8afcdd01dd67d0fc1a748ff72863994 | CLEAN (3 MINOR; wording fixed, prose only) |
| Spec | 2 | spec.md | 6b6ebe269748a7c54ae3b4840eaef55d2a9f7a33 | 2ab18f449fb42d7c43e4251093ce9d8f15a7dd70:0e653b4ca8afcdd01dd67d0fc1a748ff72863994 | CLEAN |
| plan | 3 | plan artifacts | 3775a117669c0f73847f0df84e897a1d575477bb | a3776e8a77baa8ce7b8a43d5832fce9503a84488:4a4cbf08b5f65f1aba1423ea7f1afcf43d314d0a | CLEAN |
| tasks | 1 | tasks | 2d8c7fb788cc2c4539e2e1401766f32575dd7427 | ff591577163d96497da672feb8bacecf5cd4e3e5:28e3e3c77dc73142f6e0b664941441312bd9858d | CHANGES (all fixed, prose only) |
| tasks | 2 | 2312 | fb823560657a1db78d0e9507b7f4c4d80cd0b84b | 841e33eb88caa3198d052dd00e31ba7677e9e1d4:fb823560657a1db78d0e9507b7f4c4d80cd0b84b | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Verified: the issue's "existing delivery (#1526-#1528)" has no caller since #1959 removed micold-client; spec Background records it. The clarify unit decides FR-010.

- tasks review round 1 (opus): 3 MAJOR + 3 MINOR, all fixed (T043 added, T022 files, T033 guide, T017 order, paths, Satisfies); fixed, prose only (task wording), no round 2.
