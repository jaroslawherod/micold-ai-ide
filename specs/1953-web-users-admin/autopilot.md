# Autopilot ledger — #1953 web-users-admin

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1953 "feat: web client — users, invites, roles, identity linking, audit log, signed-in browsers (owner)"; labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1953
- **Worktree branch**: feat/1953_triage-web-users-daemons
- **Started**: 2026-12-08
- **Phase**: gate M1
- **Next step**: full gate, then push and open the M1 PR.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2292 | Design PR | merged | ce407c0c8fddf738b8242b5d681e8762013f384f |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | Users screen (list, role, remove) | | in review |
| M2 | T013–T021 | full | Invites | | pending |
| M3 | T022–T028 | full | Link and unlink identities | | pending |
| M4 | T029–T035 | full | Audit log | | pending |
| M5 | T036–T046 | full | Signed-in browsers (11 tasks; one vertical slice, no acceptance split) | | pending |
| M6 | T047–T054 | full | Daemon Claude state on the orchestrator | | pending |
| M7 | T055–T059 | full | Claude state in daemons list | | pending |
| M8 | T060–T063 | full | Browser verification (e2e) | | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 854594ae4876903831fb302a672b842d3335da8d | 1d15911ff1f81a05e67b40e457211dd8ace86953:854594ae4876903831fb302a672b842d3335da8d | CHANGES: 3 MAJOR (all fixed) |
| Spec | 2 | fix diff | see commit | 4916af92b47cdfcadf697c179c447a12c0903d69:854594ae4876903831fb302a672b842d3335da8d | CHANGES: 1 MAJOR (FR-007a scope claim; fixed, wording only, checked against finding) |
| Plan | 1 | plan, research, data-model, contracts, quickstart | edb93c1ca | a8db96ac8aab20dc18b6ddfa8a1d7792d12c76fc:edb93c1ca56f8750fb40f8e451fcefd0e04a7f73 (after fixes) | CHANGES: 2 MAJOR (list_identities, access class; fixed) |
| Plan | 2 | fix diff | see commit | same | CLEAN (2 MINOR fixed, prose only) |
| Tasks | 1 | tasks.md, milestones | a3bfdc44f | 7bd84c5bc878ba8c74f90d0eaa8ce5bdab33abc3:a3bfdc44f54661ff77985ccbafe9810522d5c595 | CHANGES: 3 MAJOR (schema regen in M6, wrong mise task name, T061 too large), 3 MINOR; all fixed (task text only, checked against findings, no re-review) |
| Tasks | 2 | 2292 | 422592b26ecbe6947e764b72482bddb7739dcf3e | 3d3ea77048025f34e3f5880bdb6f28e1ddffc6a1:422592b26ecbe6947e764b72482bddb7739dcf3e | CLEAN (round-1 fixes verified; design PR spec, plan, tasks all reviewed, fixes in) |
| Review A | M1 1 | origin/main...HEAD | see commit | 442a2a4c:9ce0153b | CLEAN (3 MINOR: pl wording fixed; double useUsers read and provider label left) |
| Review B | M1 1 | M1 diff | see commit | same | CHANGES: 1 MAJOR plan drift (fixed: drift-M1.md), 1 MINOR no tdd dir (noted there); jest Verify green, Rust ws_admin proven by the full gate |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 implemented, reviewed (A clean, B drift fixed), rebased onto origin/main. The full `mise run gate` ran (log /tmp/claude-65532/s/673236774960/scratchpad/gate-1796837489.log) and was RED: fmt, clippy and doctests passed; 21 tests failed. One was ours (`ws_admin::a_role_change_shows_in_the_list_and_applies_on_the_next_message` asserted `forbidden` for a write to a daemon the rig does not have; fixed to prove the demotion through an owner-only `list_users`, committed, passes). The other 20 touch no file of this diff (process groups, gh_shim, git_credential, 0600 modes, journald, idle_stop, autospawn, daemon_stop, version_mismatch, spawn_fd_hygiene, ws_review, ws_review_pr) and fail in this sandbox the same way with the `MICOLD_*` variables unset; main's CI is green, so they are sandbox-specific. The gate hook records a tree only on a green `mise run gate`, so the push is blocked here.
Next: the orchestrator's decision (Open escalation). If CI-validated is allowed: record the tree, push, open the PR per tasks/pr.md (title `feat(1953): users screen: list, change role, remove (#1953)`, body ends `Refs #1953`, lines A clean / B drift fixed, `Local gate: full gate red only on 20 sandbox-specific tests outside this diff, left to CI`).

## Open escalation

Category: blocked. The local full gate cannot go green in this sandbox: 20 tests outside this diff fail here (listed in Handover) while main's CI is green, and each gate attempt waits over an hour on the shared build lock (holders: other worktrees' cargo runs, e.g. feat-1736 and fix-2284). Question: may M1 be pushed CI-validated (record the tree in autopilot-gate-ok), with a red CI treated as the gate failing? Options: (1, Recommended) yes: the diff is users-screen only, our one failing test is fixed and passing, the rest are sandbox failures; (2) run the gate on a host where those tests pass; (3) wait for a quieter lock and accept the same 20 red tests. Evidence: gate-1796837489.log, ws_review failing with `MICOLD_*` unset.

## Follow-ups not done

None yet.

## Notes

Tasks unit settled plan open points: refresh rows are never pruned (R-C); `/auth/link/start` needs no change, callback already returns `linked=1` / `error=<reason>` (R-D); `daemon_offline` is a new refusal reason (R-F). `speckit-analyze` fixes: split large tasks, reuse `CopyField` (no `CopyOnceField`), SC-003 qualified for pre-`sid` tokens, FR-006 email optional, FR-018 names the refresh refusals.
