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

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T014 | full | `--serve-web` serves the client on loopback and its link signs in on 3 engines | | in progress |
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

## Declined review findings

- analyze C2 (split T012, T021, T029 for size): kept whole; each implements one request path behind tests written first, and the milestones are full tier.
- analyze E2 (assert SQLite use / no app data in bundle): by design; FR-003 is covered by T004's refusal of Postgres and the default store, FR-007 by the bundle being the web export.
- analyze E3 (.gitattributes for the new guide page): `docs/user-guide/** micold-user-guide` already covers it.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 unit 1 handed over at ~145k context. Branch was reset to origin/main (ea79c54aa) by
`branch-start.sh 2285`; work below is committed as one WIP commit, NOT pushed, NOT yet compiled
(first `cargo test` was still waiting on the build lock behind another worktree).

Local setup (do not commit): `.specify/feature.json` points at specs/2296-structured-paperclip on
main; it is set to specs/1951-local-mode with `git update-index --assume-unchanged`. Detached
shells have no cargo on PATH: `export PATH=$HOME/.cargo/bin:$PATH`. A foreground wait over ~180 s
is moved to the background by the harness: start work with setsid nohup and use hold.sh.

Written, unverified (compile + run first with `mise run check`, then
`scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::` and
`... --test orchestrator -- store_`):
- T001 migration `0013_local_binding.sql` (sqlite + postgres) and fixtures `v0013.sql` (both).
- T002/T003 `AuthStore::discard_pending_local_links` (core trait + MemoryAuthStore with
  `LocalLink.superseded_at`, SQL impl in `db/auth.rs`, redeem requires `superseded_at IS NULL`);
  tests added to `store_suite.rs` and listed in `store_scan.rs` (check whether another list of the
  suite, e.g. a postgres one, needs them too).
- T004/T005 `config.rs`: `--serve-web`, `--web-dir`, `MICOLD_WEB_DIR`, `LocalSettings`,
  `Defaults::web_dir`, own origin pushed into allow list; `OrchestratorArgs.database_configured`
  set in `mod.rs::main`. Config tests written.
- T006/T011 `web.rs` (new, with unit tests), `mod web` added, `http_min::reason` 405.
- T012 partial: `ws.rs` `ApiOptions.web` routing; `mod.rs` run() sets `api.options.web`, adds the
  bound own origin (`OriginAllowList::with_origin`), `AuthParts.local`, `local_start()` (discard
  pending links, print link on a TTY else the ready line; audit `local_link_create` source=start).

Not started: T007/T008 integration tests `crates/micold-daemon/tests/orchestrator/local_mode.rs`
(plan: spawn `env!("CARGO_BIN_EXE_micold-daemon") orchestrator --serve-web --web-dir D --api-addr
127.0.0.1:<free> --data-dir T --socket T/o.sock`; `portable-pty` is a dev-dependency for the TTY
case; add `mod local_mode;` to `tests/orchestrator/main.rs`; the test file list is guarded by
`every_test_file_is_wired.rs`), T009 `packages/protocol/tests/localMode.test.ts`, T010 Playwright
`apps/client/e2e/stack/local-mode.spec.ts` + stack start in `scripts/local-stack.sh` or
`stackProcess.ts`, T013 URL derivation in `packages/protocol/src/real/{index,httpAuth}.ts`, T014
`docs/user-guide/local-mode.md` + links. Then: tick T001-T014 in tasks.md, verify.md flow (scoped
gate + review A high in its shadow, review B once, client-e2e visual pass, full gate), pr.md.
No review rounds run yet for M1.

## Open escalation

None.

## Follow-ups not done

None.
