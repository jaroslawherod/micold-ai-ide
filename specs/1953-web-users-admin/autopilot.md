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
- **Phase**: gate M2
- **Next step**: wait for CI on the M2 PR #2681 (main merged in at bf6b47e79; conflicts in the client API schema, generated types, mock, RealOrchestratorApi, refusal reasons and messages.rs resolved keeping both sides; api-types regenerated).

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2292 | Design PR | merged | ce407c0c8fddf738b8242b5d681e8762013f384f |
| #2357 | M1 | merged | 11ac7dc2ab6c82e43c357f0e7600fb42b8652d97 |
| #2681 | M2 | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | Users screen (list, role, remove) | #2357 | merged |
| M2 | T013–T021 | full | Invites | #2681 | in review |
| M3 | T022–T028 | full | Link and unlink identities | | pending |
| M4 | T029–T035 | full | Audit log | | pending |
| M5 | T036–T046 | full | Signed-in browsers (11 tasks; one vertical slice, no acceptance split) | | pending |
| M6 | T047–T054 | full | Daemon Claude state on the orchestrator | | pending |
| M7 | T055–T059 | full | Claude state in daemons list | | pending |
| M8 | T060–T063 | full | Browser verification (e2e) | | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| 1 | gate M1 | May M1 be pushed CI-validated (tree recorded), a red CI counting as the gate failing? The local full gate is red only on 20 sandbox-specific tests outside this diff. | Push CI-validated | decided by user | gate-1796837489.log |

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
| Review A | 2 | 2357 | f57cb5160f9521d7495aa052382ba528479d836c | 46d47a022ee89b81e921157e664eee8f0d844483:f57cb5160f9521d7495aa052382ba528479d836c | CLEAN (fresh sonnet reviewer on the rebased M1 diff; 2 MINOR notes, double useUsers fetch) |
| Review B | 2 | 2357 | f57cb5160f9521d7495aa052382ba528479d836c | 46d47a022ee89b81e921157e664eee8f0d844483:f57cb5160f9521d7495aa052382ba528479d836c | CLEAN (round 1 found 1 MAJOR: e2e spec missing from drift-M1.md, fixed in this head, plan-drift reports 0 UNPLANNED; jest Users 11 and protocol 324 green) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## CI

PR #2357 attempt 1: `web client e2e` failed in `playwright install --with-deps` (apt packages not found; main's run 48657929540 failed the same way at the same base, a rerun passed). `web client e2e on the real stack` timed out on `structured-default.spec.ts` (new-session dialog; no file of this diff touches it). Mutants cancelled. No code change; failed jobs rerun.

PR #2357 attempt 2 (run 48732895504): `web client e2e` failed on two real regressions of ours. `pseudo.spec.ts` "transforms the Settings page" flagged the mock user name "Second user" (data that looks like a sentence, now visible in the Users card): renamed the mock user to "Ada Lovelace" (and the jest test). `settings-layout.spec.ts` Tab order: the owner mock now has a seventh index entry, Users: the spec waits for it and expects it. `mutants on the diff` was cancelled at its 30 min budget (cargo-mutants auto timeout, no missed mutant reported): left to a rerun, nothing to fix in code. Local check: `jest tests/settings` green (183).

PR #2357 attempt 3 (run 48739696279): the web e2e failures are gone. `local stack on kind (linux)` failed with "the node has no micold-daemon:local after kind load" (image built and smoke-tested, then absent on the node; infra, main's kind job passes at the same base and no file of this diff touches the stack or images): failed jobs rerun. `mutants on the diff` hit its 30 min job cap again; it is advisory (`GUARDRAIL_MUTANTS_BLOCK: "false"`, so `ci complete` does not gate on it) and only runs on pull requests, so main has no run to compare. Nothing changed in code.

PR #2357 went CONFLICTING: rebased onto origin/main again; one conflict (the i18n `en.json` and `pl.json` key blocks, both sides additions, kept both, no duplicate keys). Local: `jest tests/settings tests/i18n` green apart from one `daemons.test.tsx` timing flake that passes alone.

## Follow-ups not done

None yet.

## Notes

CI red attempt 1 (run 50094707339, shard 3/4): ws_viewer sweep over every request kind exceeded the 100-request session burst once list_invites joined main's kinds (replace_provisioned_daemon, id 103, got rate_limited). Fixed: signed_in in ws_viewer.rs turns the session rate limit off.

Tasks unit settled plan open points: refresh rows are never pruned (R-C); `/auth/link/start` needs no change, callback already returns `linked=1` / `error=<reason>` (R-D); `daemon_offline` is a new refusal reason (R-F). `speckit-analyze` fixes: split large tasks, reuse `CopyField` (no `CopyOnceField`), SC-003 qualified for pre-`sid` tokens, FR-006 email optional, FR-018 names the refresh refusals.

M2: Review A (sonnet, diff): CLEAN, 2 MINOR left (a failed reload after create unmounts the one-time dialog; the mock never marks invites expired or redeemed). Review B (conformance): CLEAN, 1 MINOR (ledger, fixed). Verify: jest Invites 6 and protocol 341 green; ws_admin 8, invites store suite and core invite tests green. The M1 branch rebase onto main dropped the already-merged M1 commit (skipped).
