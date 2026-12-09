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
- **Supervised**: no
- **Issue**: #2286
- **Worktree branch**: feat/2286_epic-orchestrator-bots-top-level-sessions-that
- **Started**: 2026-12-09
- **Phase**: plan done
- **Next step**: tasks unit. Plan review: CLEAN in round 1 (3 MINOR, fixed prose only).

Note: the branch carries the M0 commits of PR #2287 (open, branch feat/2286-orchestrator-bot-skill,
not this run's), rebased onto origin/main on 2026-12-09. The design PR must not open until #2287
merges, or must be based so it does not re-ship those commits. The untracked `.orchestrator/` in
the worktree is the M0 bot's ledger, not this run's: leave it alone (it makes `branch-start.sh`
refuse as DIRTY, so the clarify unit skipped it). The plan unit rebased by hand onto origin/main
f1e1827eb on 2026-12-09 (conflict in `.specify/feature.json` resolved to this feature); rebase
again before the design PR.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- `.orchestrator/` (the M0 bot ledger, untracked, not this run's) made the worktree dirty, so
  `branch-start.sh` refused; the rebase onto origin/main was run by hand instead.
- `mise run test-scripts` fails on case "a row outside the section does not count" of
  `scripts/tests/check-criteria-observables.test.sh` (want exit 1, got 0). The branch changes no
  script; the failure comes from origin/main as of 2026-12-09.
