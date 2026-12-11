# Autopilot ledger — #2383 daemon-memory-pressure

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: flow chosen by orchestrator as recommended: feature, because the issue is a multi-part infra change (memory gate, cap, build limits, daemon protection, auto-resume, memory events) that needs milestones. labels: bug
- **Kind**: feature
- **Effort**: default
- **Supervised**: yes
- **Issue**: #2383
- **Worktree branch**: fix/2383_daemon-host-6-gib-cgroup-is-oom-killed-when
- **Started**: 2026-12-11
- **Phase**: spec
- **Next step**: clarify unit: no open markers in spec.md; confirm milestone split, then plan

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| none yet | Design | - | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | tbd | full | Memory gate, cap, tests, orchestrator-bot skill | - | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec 2383 | 1 | spec | a18880a9b4c7fd341c397d2d98090d8d8293658f | 2eb2db634899ec0db5959b4cab0d0d3f94d1deff:42c0013e4defe0de485dd3990490208caa494a04 | CHANGES: 4 MAJOR (fixed) |
| Spec 2383 | 2 | spec | a18880a9b4c7fd341c397d2d98090d8d8293658f | bee99db8149b3eaca5c4110d8b76b97826d8f011:a18880a9b4c7fd341c397d2d98090d8d8293658f | CHANGES: 2 MAJOR (fixed; self-checked, not re-reviewed) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.
