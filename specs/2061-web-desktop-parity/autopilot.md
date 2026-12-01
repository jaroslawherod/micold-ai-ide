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
- **Phase**: spec
- **Next step**: clarify unit on specs/2061-web-desktop-parity/spec.md

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2060 | previous run on branch | merged | 2021582 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | tbd | full | create, drive (live terminal I/O) and end sessions | — | pending |
| M2 | tbd | full | projects and worktrees | — | pending |
| M3 | tbd | full | structured agent sessions | — | pending |
| M4 | tbd | full | review, navigation, settings | — | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | May every signed-in user run sessions on a daemon they can see (spec Assumption)? | PENDING jaro decision; recommended yes | — | spec.md Assumptions |
| D2 | spec | SC-006 lets a desktop inventory item be dropped with jaro's sign-off | assumed allowed, needs jaro sign-off per item | — | spec.md SC-006 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| spec | 1 | spec.md | 32df015 | 32df015340b63b927182c5e6b6c8118165276db2:20215827172c4734346067d51c7686dbff5e4cc0 | findings F1-F6 applied, re-review pending |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Spec review round 1 done; findings F1-F6 applied in the fix round (FR-012/013, SC-002/004/005/006, inventory section, US2-US4 provisional). Round 2 (sonnet) next.

