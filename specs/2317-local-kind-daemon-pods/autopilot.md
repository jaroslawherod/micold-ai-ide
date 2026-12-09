# Autopilot ledger — #2317 local-kind-daemon-pods

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: #2317 Local kind stack: run 2 daemons, each in its own pod separate from the orchestrator. Mid-unit additions from the orchestrator: daemons.resources with limits.cpu "4" and limits.memory 6Gi, chart tests assert both; then SCOPE CHANGE (latest issue comment): interim step only, daemons stay sidecars of the orchestrator pod, 2 by default (MICOLD_LOCAL_DAEMONS), bounded resources; separate pods/enrollment out of scope. labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2317
- **Worktree branch**: feat/2317_local-kind-stack-run-2-daemons-each-in-its-own-pod
- **Started**: 2026-12-09
- **Phase**: clarify
- **Next step**: clarify unit on specs/2317-local-kind-daemon-pods/spec.md

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Separate daemon pods or sidecars? | Sidecars of the orchestrator pod (interim); pod split is follow-up, out of scope | user (via orchestrator) | issue #2317 latest comment |
| D2 | spec | Daemon resource limits | limits.cpu "4", limits.memory 6Gi in daemons.resources; requests 500m / 512Mi | user (via orchestrator); requests agent-resolved | issue #2317 comment |
| D3 | spec | Who creates separate daemon pods later? | The orchestrator as operator (#1957 Provisioner, #2142 resources, #1740), never the chart: no StatefulSets, enroll Service or tokens in the chart | user (via orchestrator) | issue #2317 latest comment |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 26a3eb3df277f1a4dc5e40a81e9a3679569aa05e | 026dc8c7f43f1796859c6ee31fa84f550a7f2f3f:7e4a7ad8dd0cd67dd76cfa0c33c4e36357f5da56 | CHANGES: 1 MAJOR, 3 MINOR (all fixed) |
| Spec | 2 | spec.md fix diff | 26a3eb3df277f1a4dc5e40a81e9a3679569aa05e | 0530bf8d6662432378d6ab080604953ebe20d69a:26a3eb3df277f1a4dc5e40a81e9a3679569aa05e | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Separate daemon pods with enrollment (`--enroll-listen`, Service, per-daemon tokens): out of scope by the scope change; the orchestrator tracks the follow-up issue.
