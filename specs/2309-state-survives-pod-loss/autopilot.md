# Autopilot ledger — #2309 state-survives-pod-loss

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2309, jaro 2026-12-09, local kind stack: "when I added the project back it noticed the past sessions but I've added them as terminal which simply doesn't work / it looks like part of data is lost with restart or recreate of daemon / or orchestrator / the data for orchestrator and daemon should be in 100% stored at volume so it's not lost / e.g. when pod is dropped it should restore its state"; labels: bug, enhancement, in-progress, flow:feature
- **Kind**: feature (switched from bugfix, BUG-2309 in specs/2071-persistent-local-kind-stack/bugs)
- **Effort**: high
- **Supervised**: yes
- **Issue**: #2309
- **Worktree branch**: claude/project-thread-nt4ivh
- **Started**: 2026-12-09
- **Phase**: spec
- **Next step**: spec review round 3 (sonnet), then clarify (one marker: retention of task rows of a daemon that never returns)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| none yet | Design | - | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | to be set by tasks | full | Slice one (FR-001 to FR-006, e2e for them): structured Auto discovery, task book on the volume, structured Restart, pod-deletion e2e, docs, chart check (the former T044-T051 of 2071) | - | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Owner decision for persisting session records and handovers | jaro's #2309 words are the decision; amend 2126 FR-023 explicitly | orchestrator | specs/2309-state-survives-pod-loss/spec.md#Clarifications |
| D2 | spec | Where the former T044-T051 live | Carried over to this feature as milestone 1; spec 2071's tasks, plan and spec are back to main plus a pointer line | agent-resolved | specs/2071-persistent-local-kind-stack/spec.md |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec 2309 | 1 | spec.md | d8fb210a18b181019e0e3badc739cbfb2abdcf46 | 2696ca9c2886222b1c4bb01999ef12e74b348f9f:d8fb210a18b181019e0e3badc739cbfb2abdcf46 | CHANGES (F1-F4 MAJOR, F5-F7 MINOR; all fixed in 5fdf32da) |
| Review spec 2309 | 2 | spec.md fix diff | 5fdf32da078414f33d38c61740116be056406a8f | dd36bb7583f484e3f8d797d1c24e646ab1fe3cbd:5fdf32da078414f33d38c61740116be056406a8f CHANGES (F1 MAJOR, F2-F4 MINOR; all fixed in the round-3 commit) |
| Review spec 2309 | 3 | spec.md fix diff | fcc068228c8ce59d36f0af3707bed4329da428c2 | 15f568fdbfe213cc7335061dc7412fb43ef302e7:fcc068228c8ce59d36f0af3707bed4329da428c2 | pending (prompt /tmp/scratch-2309/spec-review-r3-prompt.txt) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.
