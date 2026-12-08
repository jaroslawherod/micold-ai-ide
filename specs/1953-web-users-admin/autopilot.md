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
- **Phase**: implement M1
- **Next step**: M1 client half (T001, T002, T010, T011, T012), then verify, reviews, gate, PR. See Handover.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2292 | Design PR | merged | ce407c0c8fddf738b8242b5d681e8762013f384f |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | Users screen (list, role, remove) | | pending |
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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 unit 1 stopped at the 150k cap. Branch `feat/1953_triage-web-users-daemons` was reset to origin/main; work is uncommitted-then-committed as `wip(1953): M1 server and protocol half` (no PR yet).

Done (uncommitted tree was committed; verify with `git show --stat HEAD`):
- T003/T004/T005/T006/T007: `AuthStore::identities` (core trait, `MemoryAuthStore`, `SqlAuthStore` in `crates/micold-daemon/src/orchestrator/db/auth.rs`, store_suite case `identities_list_active_users_only`), `RequestBody::ListUsers`, `ServerBody::Users`, `UserRow`, `IdentityRow` (messages.rs), classify (`list_users` in SettingsWrite, KINDS and test table), `UserOps::list` + ws.rs handler, `crates/micold-daemon/tests/orchestrator/ws_admin.rs` (registered in main.rs).
- T008/T009: `listUsers` in `packages/protocol` (api.ts `UserSummary`/`UserIdentity`, RealOrchestratorApi, mock, tests users.test.ts, mockContract.test.ts, api.test.ts); `mise run api-types` regenerated schema and generated ts. Protocol jest 303 pass, typecheck green.
- Rust tests were started in the background (core: `identities_lists`, classify; orchestrator: `ws_admin`, `identities_list`); results in scratchpad `core.log`/`orch.log`. NOT yet confirmed green: re-run them first (`scripts/build-lock.sh cargo test -p micold-core` then `... -p micold-daemon --test orchestrator -- ws_admin identities_list`).

Next (client half, `apps/client`, run jest with `mise exec`'s pnpm: `export PATH="$(dirname "$(mise which pnpm)"):$PATH"`; `pnpm install --frozen-lockfile` already done):
- T001/T002: `ConfirmDialog` (tests/components/ConfirmDialog.test.tsx, src/components/ConfirmDialog.tsx) over `AppDialog` (pattern: `features/projects/ForgetProjectDialog.tsx`, `useRequest`); title, named target, confirm, cancel, fits 360 px.
- T010/T011: `features/settings/Users.tsx` + tests/settings/Users.test.tsx (use `openSettings` from tests/support/settings; mock has users `owner` (own subject "1") and `u2` viewer; `mock.control.setOwner(false)` for non-owner). Add section `users` to `SETTINGS_SECTIONS`/`TITLES`/`SectionBody` in SettingsPage.tsx, owner-only filtering (hide entry for non-owner; deep link `?section=users` shows a not-allowed state); en.json/pl.json strings (catalog parity test exists) and refusal keys `last_owner`, `unknown_user` in `REFUSALS` of `features/session/errors.ts` (`refusal.lastOwner` "The last owner cannot be changed", `refusal.unknownUser`); `unknown_type` already maps to `error.unknownType`. Card layout below 600 px via `useLayout().wide`. On `unknown_user` refresh the list.
- T012: users screen section in `docs/user-guide/web-client.md` (CI's check-user-guide-updated).
- Then: tick T001-T012 in tasks.md, verify (Verify commands in milestone brief), scoped gate, review A (code-review high) and B (conformance, sonnet), full `mise run gate`, PR per tasks/pr.md (title `feat(1953): users screen: list, change role, remove (#1953)`, body ends `Refs #1953`).



## Open escalation

None.

## Follow-ups not done

None yet.

## Notes

Tasks unit settled plan open points: refresh rows are never pruned (R-C); `/auth/link/start` needs no change, callback already returns `linked=1` / `error=<reason>` (R-D); `daemon_offline` is a new refusal reason (R-F). `speckit-analyze` fixes: split large tasks, reuse `CopyField` (no `CopyOnceField`), SC-003 qualified for pre-`sid` tokens, FR-006 email optional, FR-018 names the refresh refusals.
