# Autopilot ledger — #2286 orchestrator-bots-m1-depth

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Epic #2286, milestone M1 only ("depth and roles in the daemon"), chosen by the user:
  setting `orchestrator.max_depth` (default 3, hard maximum 4); creation of a worktree or session
  whose parent chain would exceed it is refused with a clear reason; `neighbourhood` reports `depth`
  and `role` (bot, lead, worker); test: in-process daemon test for the refusal and for
  neighbourhood. M0 and M2 to M6 out of scope. labels: enhancement, effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: yes
- **Issue**: #2413 (M1a of epic #2286)
- **Worktree branch**: feat/2413_depth-limit-for-orchestrator-roles
- **Started**: 2026-12-09
- **Phase**: design PR #2328 merged; milestones M1-M3 then close (run under #2413 by bot-2341)
- **Next step**: milestone M1, continue at T010 (see *Handover*).

Note: PR #2287 (M0 skill, not this run's) squash-merged as 6e84226ec. The branch was recut on
2026-12-09 as feat/2286_m1-depth-limit from origin/main with this run's spec, clarify and plan
commits cherry-picked; the old branch feat/2286_epic-... is abandoned. The untracked
`.orchestrator/` in the worktree is the M0 bot's ledger, not this run's: leave it alone (it makes
`branch-start.sh` refuse as DIRTY, so units skip it).

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2328 | design (spec, plan, tasks, milestones) | merged | 99799fb55 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T016, T028 | full | agent tools refuse worktrees/sessions deeper than `session.max_depth` with `depth_limit`; links store depth | — | in progress (T001–T009 done) |
| M2 | T017–T021, T029 | full | `neighbourhood` reports `max_depth`, `depth`, `role`; bot skill uses them | — | todo |
| M3 | T022–T025, T030 | light | live edit of `session.max_depth` in force within 5 s; invalid edit kept out, `last_error` V20 | — | todo |

Polish T026–T027 changes no code: left to the close unit. M1 holds Foundational (10 tasks) plus
US1 (6 + T028); the story itself is under 10 tasks, so it is not split. Behavior ids `[A*]`/`[U*]`
of `tdd/test-list.md` mark the tasks (speckit-tdd-plan); the suite baseline is left to M1.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Role meaning | positional: bot depth 0, worker at max, lead between ("may create children") | agent-resolved | spec.md#Assumptions |
| D2 | spec | Does the limit bind the user's own app actions? | no, agent tools only | agent-resolved | spec.md#Assumptions |
| D3 | clarify | Name and place of the depth setting (FR-001) | `session.max_depth`, daemon-wide; not `[orchestrator]` (presence means linking, O1 requires url, L2) and not per project | agent-resolved | docs/user-guide/daemon-configuration.md#orchestrator; daemon_config/validate.rs O1, L2 |
| D4 | clarify | Restart needed to change it? | no: `[session]` is live; invalid edit keeps last good config and reports `last_error` | agent-resolved | docs/user-guide/daemon-configuration.md#loading-and-live-reload |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | design | 6aab37405a16476b992063594fbc756924530ac1 | 21557ff6c127d4384746fc886ecc2b48de7f5fb0:51004082a7c6e6d5af5da69d99a371a639cbd5eb | CHANGES: 1 MAJOR, 2 MINOR (all fixed) |
| Spec | 2 | design | 6aab37405a16476b992063594fbc756924530ac1 | 1bf0355090521f62d13270bda7ac4cc076f9226b:6aab37405a16476b992063594fbc756924530ac1 | CLEAN |
| Plan | 1 | design | 6da6a6c537420542e0986451eb3b62833f5f4050 | 65663575de8eb6277145f84db5f4c3d71d723636:c4a1274f5e6e1b82baf8ee590fb55e5fc2050c52 | MINOR-ONLY: 3 MINOR (backfill in retire, literal dir_name before depth, relocation test), fixed prose only |
| Tasks | 1 | design | faeb64a882ca6ca28d1b0db9404265d2ddf6d3fc | 7ea24b22172b6b8e633d7da6f5c37ed004db4a6a:faeb64a882ca6ca28d1b0db9404265d2ddf6d3fc | CHANGES: 3 MAJOR (M3 Verify target, e2e Verify skips without kind, T022 fixture), 3 MINOR; all fixed |
| Tasks | 2 | fix diff | e619a047c973383957bd4736157bbefc7f027f89 | 3400fc49e56ba8c199900564630b601e8745a3c6:e619a047c973383957bd4736157bbefc7f027f89 | CLEAN |
| Plan | 1 | design | e619a047c973383957bd4736157bbefc7f027f89 | 65663575de8eb6277145f84db5f4c3d71d723636:c4a1274f5e6e1b82baf8ee590fb55e5fc2050c52 | MINOR-ONLY (re-recorded after cherry-pick, content identical) |
| PR review | 1 | 2328 | a195b01b62c7ba9b3b5a251ce7bca4f6427b8ef4 | ac21b1f11a9878b6dc5f9362a3437152b974588e:a195b01b62c7ba9b3b5a251ce7bca4f6427b8ef4 | CLEAN (tasks rubric, PR head check) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 unit 1 handed over at 150k context (2026-12-12). Previous PR #2328 merged as 99799fb55;
`branch-start.sh 2328` merged origin/main (c16b9c499).

- Done (core, committed, not pushed, no PR): T001–T009 via speckit-tdd-run, cycles 1–5 in
  `tdd/cycle-log.md`, U1–U24 DONE in `tdd/test-list.md`. `micold_core::depth` (`Depth`, `MaxDepth`,
  `Role`, `RefusalTarget`, `DepthRefusal` with `message()` and `naming(dir)`), `ErrorCategory::DepthLimit`,
  `ParentLink.depth`, `worktree_parent::{Placement, place, depth_of}` + backfill, `ParentView.parent_depth`,
  `Session::max_depth()` + V20 + `session.max_depth:` print.
- **The daemon crate does not compile yet**: `wp::record` now takes `Option<&Placement>`
  (`crates/micold-daemon/src/catalog.rs:1854`). That is T010.
- Next: T010 (plan: add `DaemonState::max_depth()` and a `DaemonState` helper that runs
  `place(choice, &worktree_parent_views(project), max_depth())`, so daemon tests that call
  `state.record_worktree_parent(.., Some(&ParentChoice))` (mcp_cross_session.rs:246,
  mcp_create_session.rs:1294/1346, mcp/mcp_worktree_parent.rs:391, mcp_worktree_parent_visibility.rs:86,
  mcp_lifecycle_tools.rs:139, catalog.rs tests ~3182) get a `Placement` from it), then T011–T016, T028,
  then verify.md. Check that the new `session.max_depth:` print line does not break a pinned
  `config check` output in daemon tests (`grep -rn "network.ca_file:\|session.files:" crates/*/tests`).
- No review rounds run yet. Scratch runner: `/tmp/claude-2413/t.sh <log> cargo test ...` (detached,
  `RUN_EXIT=`), wait with `scripts/autopilot/hold.sh <log> '^RUN_EXIT='`.

## Open escalation

None.

## Follow-ups not done

- `.orchestrator/` (the M0 bot ledger, untracked, not this run's) made the worktree dirty, so
  `branch-start.sh` refused; the rebase onto origin/main was run by hand instead.
- `mise run test-scripts` fails on case "a row outside the section does not count" of
  `scripts/tests/check-criteria-observables.test.sh` (want exit 1, got 0). The branch changes no
  script; the failure comes from origin/main as of 2026-12-09.
