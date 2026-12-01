# Autopilot ledger — #2061 web-desktop-parity

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Web client (apps/client, packages/protocol) must become the full replacement for the removed iced desktop app (#2048 / #1959); today read-only; must create, send to and end sessions; i18n required; check latest npm/crates versions before adding deps. labels: none
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2061
- **Worktree branch**: claude/project-thread-c630wm
- **Started**: 2026-12-01
- **Phase**: milestones
- **Next step**: dispatch milestone unit M1b (T012–T016) in a fresh thread

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2060 | previous run on branch | merged | 2021582 |
| #2063 | M1a | merged | f22161c |
| #2062 | design (spec, plan, tasks) | merged | 7aa73ba89 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1a | T001–T011 | full | daemon byte log, protocol types, authz (tests only) | #2063 | merged f22161c |
| M1b | T012–T016 | full | orchestrator session control + terminal over WS (tests only) | — | pending |
| M1c | T017–T030 | full | web client UI + e2e: start, type, resize, scrollback, end | — | pending |
| M2 | T031–T042 | full | rename, paste, switching, lost connection, resume proof | — | pending |
| M3 | T043 (provisional) | full | projects and worktrees | — | pending |
| M4 | T044 (provisional) | full | structured agent sessions | — | pending |
| M5 | T045 (provisional) | full | review, navigation, settings | — | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | May every signed-in user run sessions on a daemon they can see (spec Assumption)? | yes (jaro, 2026-12-01); isolated in orchestrator/authz.rs may_drive (research R8) | user | spec.md Assumptions |
| D2 | spec | SC-006 lets a desktop inventory item be dropped with jaro's sign-off | assumed allowed, needs jaro sign-off per item | — | spec.md SC-006 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| plan+tasks | 1 | plan.md, tasks.md | 4a67aa2 | — | findings 1-5 applied (M1 split into M1a/M1b/M1c, plan table matched, TDD red/green split, i18n tasks T022-T023, authz regression + pinned versions), re-review pending |
| spec | 2 | spec.md | dce70d1 | — | passed (per orchestrator) |
| spec | 1 | spec.md | 32df015 | 32df015340b63b927182c5e6b6c8118165276db2:20215827172c4734346067d51c7686dbff5e4cc0 | findings F1-F6 applied, re-review pending |

## Declined review findings

- M1a review A nit: `refuse_drive` answers a failed directory list with a typed `internal` error instead of closing the socket; a write keeps the socket open on purpose (declined).

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1a merged (#2063, f22161c), conformance review B passed. Next: fresh thread runs `/speckit-autopilot resume` to dispatch M1b (T012–T016); see Follow-ups for the 2 items deferred to M1b and research R3 on SessionCreate + SessionOpenShell.

## Open escalation

None.

## Follow-ups not done

- M1b (T014): `terminal_input`/`terminal_resize`/`close_terminal` name no daemon; serve them only for sessions in the socket's set of `open_terminal`s that passed `may_drive` (review A).
- M1b: on `SessionExited`/restart the orchestrator sends `terminal_ended`/reopens the log (new epoch gives `terminal_reset`); the daemon stream ends at PTY EOF (review A).
- M1b: a "Terminal" kind also starts the provider CLI as primary (R3); decide whether to `SessionStop` it.
- Review B (conformance) not run in this unit: no subagent tool; run it before merging.

- US1 split into M1a, M1b, M1c and M2 (milestones.md rule 3: each about 800 lines or fewer); epic milestones stay M3-M5.
- Plan and tasks written by one unit without reviews (no Agent tool): plan review and tasks review still owed, then speckit-analyze and checklist closing.
- Plan decision: daemon raw output log (4 MiB ring, byte offsets) instead of grid frames, research R1; rename reuses WorktreeRename (R7); T001 (M1a) confirms shell-primary create (R3).

