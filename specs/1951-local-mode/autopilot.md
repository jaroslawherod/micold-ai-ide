# Autopilot ledger — #1951 local-mode

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: `/speckit-autopilot #1951` — feat: local mode. `micold-daemon orchestrator --serve-web` binds 127.0.0.1, serves the web bundle from the API's origin, prints a one-time access link, and exchanges it for an owner session cookie. A systemd user unit starts it on login. Stores on SQLite through #1948's traits. labels: flow:feature, effort:low
- **Kind**: feature
- **Effort**: low
- **Supervised**: no
- **Issue**: #1951
- **Worktree branch**: feat/1951_triage-local-mode
- **Started**: 2026-12-07
- **Phase**: tasks
- **Next step**: M1 in progress (see Handover); design PR #2285 merged; after its merge, milestone M1. Checklists all ticked; specs-only gate passed at 2e9f03e0c. Rebased on main 2026-12-09: only conflict `.specify/feature.json` (feature pointer), resolved to main's value so the PR is specs-only; verdicts did not carry (conflict resolution); round 3 re-review of spec, plan and tasks at the rebased head found migration 0012 taken on main (renumbered to 0013) and prose fixes; round 4 CLEAN at 49b355bc.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2285 | design | merged | ea79c54aa91100a73e4725184bee7da1db99a95e |
| #2329 | M1 | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T014 | full | `--serve-web` serves the client on loopback and its link signs in on 3 engines | #2329 | in review |
| M2 | T015–T024 | full | cookie replay and spent links grant nothing; refusals audited | | pending |
| M3 | T025–T032 | full | `local link`/`reset` commands and systemd user unit | | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | What does #1951 own vs #1733 (open)? | #1951: --serve-web, loopback bind, same-origin bundle, one-time link, owner session, unit, SQLite. #1733: providers, invites, bootstrap code, token model, network bind rule. | agent-resolved | spec.md#context-and-ownership; #1733 body "local access link (#1951 serves it)" |
| D2 | clarify | FR-008: may the link go to the systemd user journal, or an owner-only file? | Neither: print the link at start only when stdout is a terminal; otherwise print a line naming the link command (no link created at start, never written to a file). Round 2: no critical ambiguities. | agent-resolved | spec.md#FR-009, #SC-004 (no secret in logs or stored records) |
| D3 | plan | #1733 merged: what does #1951 still build? | Reuse #1733's link create/redeem (10-min TTL), `/auth/local`, loopback cookie rule, WS auth, client `?link=` redemption. #1951 adds --serve-web/bind/default port, same-origin static serving, link at start (TTY) + `local link`/`reset` over the Unix socket, supersede/restart discard of pending links, per-origin refresh binding (FR-013), unit install, strings. Spec FR-010 aligned to 10 min. | agent-resolved | research.md#R1; crates/micold-core/src/orchestrator/signin.rs LOCAL_LINK_TTL_SECS |
| D4 | tasks | Milestones: M1 = Setup+Foundational+US1, M2 = US2, M3 = US3 (two P1 stories) | US2 is its own milestone; M1 ships on #1733's auth (loopback, one-time link) and M2 adds the binding. Plan file table and test locations aligned to tasks after analyze (F1, F2, A2). | agent-resolved | tasks.md#milestones |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | design | 176efcd998968e6b956d90dccbce6efdc80e22d9 | 403dc26b1a9ff79ad774bef80ed7187a496a3e93:0ca13089368ed9ab80c5d19953e5ee51ccc3956a | CHANGES: 6 MAJOR 2 MINOR, all fixed |
| Spec | 2 | design | c126e01906b604dd06a64335c57303e9200ceb89 | 7f5506eea1c5c41326c0400da62f2abb8992e7bc:176efcd998968e6b956d90dccbce6efdc80e22d9 | MINOR-ONLY: 2 MINOR fixed, prose only |
| Plan | 1 | design | ba60a33892a6be6ce8cb6f4258402a4cddcf8090 | a144f545a06c939cfef390dcd5efafd70168b053:1c8e42b9c00b51979cd25f0abe01cfaababc7993 | CHANGES: 5 MAJOR 3 MINOR, all fixed |
| Plan | 2 | design | 9a05ca0078038ec17b0bcecf12a31a79bebb6264 | 3df8cf54665ad1826f0e909e012530a13c43efa7:ba60a33892a6be6ce8cb6f4258402a4cddcf8090 | MINOR-ONLY: 3 MINOR fixed, prose only |
| Tasks | 1 | design | a4cfec08e037ec56e4bc94b57ea371f2112ca0da | f13fe24567d701fcc4e4da85daa57ed3cd7e66ed:a4cfec08e037ec56e4bc94b57ea371f2112ca0da | CHANGES: 3 MAJOR 1 MINOR, all fixed |
| Tasks | 2 | design | 2e9f03e0cd336efd421b97d0362a318f49b25eb6 | 443dfefd13442e3fc639322d56ffe5f09505aea2:2e9f03e0cd336efd421b97d0362a318f49b25eb6 | CLEAN: 1 MINOR (M1 Verify `store_suite` filter) checked: module of the `orchestrator` test target, no change |
| Spec | 3 | design | a9ffec565e1d65d633f99b4ff1a0c668f489100d | a86dc288b4ed3f1f92049e6bf3f814cd31b50154:a9ffec565e1d65d633f99b4ff1a0c668f489100d | CHANGES: 1 MAJOR (stale checklist note) 3 MINOR, all fixed, prose only |
| Plan | 3 | design | a9ffec565e1d65d633f99b4ff1a0c668f489100d | a86dc288b4ed3f1f92049e6bf3f814cd31b50154:a9ffec565e1d65d633f99b4ff1a0c668f489100d | CHANGES: 1 MAJOR (migration 0012 collides with main) 1 MINOR, all fixed |
| Tasks | 3 | design | a9ffec565e1d65d633f99b4ff1a0c668f489100d | a86dc288b4ed3f1f92049e6bf3f814cd31b50154:a9ffec565e1d65d633f99b4ff1a0c668f489100d | CHANGES: 1 BLOCKER (migration 0012 collides with main) 1 MINOR, all fixed |
| Spec | 4 | design | 49b355bcbfa771bd5647c9db26c2440fde79ed75 | 93c43fd175fb6f537b811857f806e5ec2e0621c9:49b355bcbfa771bd5647c9db26c2440fde79ed75 | CLEAN: scoped re-review of round 3 fixes |
| Plan | 4 | design | 49b355bcbfa771bd5647c9db26c2440fde79ed75 | 93c43fd175fb6f537b811857f806e5ec2e0621c9:49b355bcbfa771bd5647c9db26c2440fde79ed75 | CLEAN: scoped re-review of round 3 fixes |
| Tasks | 4 | design | 49b355bcbfa771bd5647c9db26c2440fde79ed75 | 93c43fd175fb6f537b811857f806e5ec2e0621c9:49b355bcbfa771bd5647c9db26c2440fde79ed75 | CLEAN: scoped re-review of round 3 fixes |
| Review A | 1 | 2329 | 4ee854278036e484a0d776b788ac2bc85cb9955f | 70453d3950c0be919a21125523d1cd001962eecb:a400971de72efe6f3e517ae74dbb71b8ac74e3bc | CHANGES: 2 important fixed (hashed asset 404, superseded refusal), 4 nits left; see rounds 2-3 |
| Review B | 1 | 2329 | 4ee854278036e484a0d776b788ac2bc85cb9955f | 70453d3950c0be919a21125523d1cd001962eecb:a400971de72efe6f3e517ae74dbb71b8ac74e3bc | CHANGES: drift-M1.md written, Verify covered by gate, TDD dir declined; fixes re-reviewed in rounds 2-3 |
| Re-review of fixes | 2 | 2329 | 4ee854278036e484a0d776b788ac2bc85cb9955f | c10df89af79cee2b5019eae4cf734bf2e7ea1ad1:be642d305a04962cdddf79f3197b5747233c50ad | CHANGES: MAJOR no test for superseded message, fixed in 4ee85427 |
| Re-review of fixes | 3 | 2329 | 4ee854278036e484a0d776b788ac2bc85cb9955f | ad0adaae2abdc0ed020edab2ee2ea762fec3ef2e:4ee854278036e484a0d776b788ac2bc85cb9955f | CLEAN |

## Declined review findings

- analyze C2 (split T012, T021, T029 for size): kept whole; each implements one request path behind tests written first, and the milestones are full tier.
- analyze E2 (assert SQLite use / no app data in bundle): by design; FR-003 is covered by T004's refusal of Postgres and the default store, FR-007 by the bundle being the web export.
- analyze E3 (.gitattributes for the new guide page): `docs/user-guide/** micold-user-guide` already covers it.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

Local gate cannot go green here. With GH_TOKEN, GITHUB_TOKEN, MICOLD_DAEMON_CONFIG, MICOLD_*, GIT_CONFIG_* unset and a throwaway git identity, 24 of 8148 tests still fail (was 48). Ten are stable and the same on origin/main (archive of 5d4ed3ad): process-group kills (process::tests x2, supervisor x2, startup_script), terminal_history_store 0700 (dir comes out 0o2700), two orchestrator ws_review tests, missing ssh-keygen, git-identity test (my identity config defeats it). The rest are load flakes behind other worktrees' builds. Question: push on the strength of CI instead of a green local gate (needs the user to record the tree)? Recommended: yes.

## Follow-ups not done

None.

## M1 review notes

Review A (code-review high): 6 findings; fixed the missing hashed asset 404 / no-cache shell and the superseded-link refusal; the rest (nits: ready-line names `local link`, which M3 adds; web.rs Response type; e2e flag in the local bundle; docs of the same-origin default) left. Review B (sonnet): F1 Verify covered by the gate's lib run; F2 drift-M1.md written; F3 no TDD artifacts kept. Full gate: fmt and clippy green; tests 8097 passed, 48 failed in unrelated environment-bound tests (process groups, git credentials, daemon stop, review git tests); every local_mode, store and auth test passed; CI validates.
