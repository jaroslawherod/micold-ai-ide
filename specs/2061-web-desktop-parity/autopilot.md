# Autopilot ledger — #2061 web-desktop-parity

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Web client (apps/client, packages/protocol) must become the full replacement for the removed iced desktop app (#2048 / #1959); today read-only; must create, send to and end sessions; i18n required; check latest npm/crates versions before adding deps. labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2061
- **Worktree branch**: claude/project-thread-d4uyd2
- **Started**: 2026-12-01
- **Phase**: tasks
- **Next step**: orchestrator: plan review (rubrics/plan.md) and tasks review (rubrics/tasks.md), speckit-analyze, then gate + design PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2060 | previous run on branch | merged | 2021582 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T028 | full | start, type, resize, end a terminal session (xterm.js) | — | pending |
| M2 | T029–T035 | full | rename, paste, switching, lost connection, resume proof | — | pending |
| M3 | T036 (provisional) | full | projects and worktrees | — | pending |
| M4 | T037 (provisional) | full | structured agent sessions | — | pending |
| M5 | T038 (provisional) | full | review, navigation, settings | — | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | May every signed-in user run sessions on a daemon they can see (spec Assumption)? | proceeding on recommended yes, still pending jaro; isolated in orchestrator/authz.rs (research R8) | orchestrator | spec.md Assumptions |
| D2 | spec | SC-006 lets a desktop inventory item be dropped with jaro's sign-off | assumed allowed, needs jaro sign-off per item | — | spec.md SC-006 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| spec | 2 | spec.md | dce70d1 | — | passed (per orchestrator) |
| spec | 1 | spec.md | 32df015 | 32df015340b63b927182c5e6b6c8118165276db2:20215827172c4734346067d51c7686dbff5e4cc0 | findings F1-F6 applied, re-review pending |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- US1 split into M1+M2 (milestones.md rule 3: ~35 tasks, well over 800 lines); epic milestones renumbered M3-M5 in spec.md and here.
- Plan and tasks written by one unit without reviews (no Agent tool): plan review and tasks review still owed, then speckit-analyze and checklist closing.
- Plan decision: daemon raw output log (4 MiB ring, byte offsets) instead of grid frames, research R1; rename reuses WorktreeRename (R7); T001 confirms shell-primary create (R3).

