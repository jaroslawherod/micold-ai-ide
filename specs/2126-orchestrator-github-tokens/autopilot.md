# Autopilot ledger — #2126 orchestrator-github-tokens

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "do youy have on road map to support multiple github tokens / it should work in way that tokens are owned by orchiestrator and it can pass it do daemon bsed on projects / the daemon is kind of worker and can get a task from diffrent projects" (jaro 2026-12-04); extra: "daemon can list github tokens". labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2126
- **Sub-epics**: A #2128 (M1-M3), B #2129 (M4-M7, M5 cut into M5a and M5b), C #2130 (M8-M10)
- **Sub-epic D**: remote daemons with resource limits (M11-M14), issue #2142, design PR #2141 (branch claude/project-thread-9hn06y)
- **Sub-epic E**: MCP credential relay and session env allowlist, issue #2175, ledger autopilot-2175.md (branch claude/project-thread-j6nphh)
- **Worktree branch**: claude/project-thread-61txfj
- **Started**: 2026-12-04
- **Phase**: implement (M6 part 1 pushed as draft #2184; handover)
- **Next step**: continue M6 from *Handover* (held tokens, migration, client, docs), then gate and reviews

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2131 | Design | merged | 3de3c6054 |
| #2136 | M1 | merged | fb5877c1b |
| #2138 | M2 | merged | c6c21ad95 |
| #2139 | M3 | merged | 4a4ed19e8 |
| #2144 | M4 | merged | 1545dc5b1 |
| #2161 | M5a | merged | f4c645c49 |
| #2180 | M5b | merged | 0791789 |
| #2184 | M6 | draft (part 1, handover) | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | token store, API, web section, version range | #2136 | merged |
| M2 | T016–T021 | full | GitHub reads in orchestrator | #2138 | merged |
| M3 | T022–T027 | full | e2e of A, image smoke test | #2139 | merged |
| M4 | T028–T034 | full | project registry, mapping control | #2144 | merged 1545dc5b1 |
| M5a | T035–T041 | full | work orders, session from a work order | #2161 | merged f4c645c49 |
| M5b | T042–T048i | full | per-task token hand-over, clone order and worktree create with the orchestrator's token (private submodules) | #2180 | merged 0791789 |
| M6 | T049–T057c | full | migration, per-daemon retirement, session orders | #2184 (draft) | part 1 done (T049, T057a–c, FR-013 refusal); handover |
| M7 | T058–T061 | full | e2e of B on kind | | pending |
| M8 | T062–T066 | full | Jira and review settings | | pending |
| M9 | T067–T073 | full | stateless daemon | | pending |
| M10 | T074–T077 | full | final e2e, release smoke | | pending |
| M11 | T078–T083 | full | pairing link, installer | | pending (after #1729, #1730) |
| M12 | T084–T089 | full | daemon choice, per-session limits model | | pending |
| M13 | T090–T096a | full | per-session cgroup enforcement, usage | | pending |
| M14 | T097–T100 | full | e2e kind plus remote daemon | | pending |

## Decisions

- Plan D9 daemon choice: explicit request, else online placement with fewest sessions, ties by id. D10 restart: idempotent setup re-sent automatically, running session becomes interrupted with a user Restart. D8 migration: contracts/migration.md. D11 settings-write = Owner role only. None escalated.

- Q5 (FR-023): everything at once. The orchestrator owns all project config incl. Jira and review settings; daemon stateless outside local mode; `projects.json` retired outside local mode; no Epic B follow-up; e2e and image smoke test inside the feature's milestones, the feature is not done until they pass (jaro 06:32).
- Sizing: 10 milestones in 3 sub-epics (A tokens and reads M1-M3, B registry and work orders M4-M7, C stateless daemon M8-M10), each a GitHub issue under #2126, e2e inside each. Proposed to the orchestrator; issues not yet created.
- Q1 (FR-006): explicit mapping wins, then repo-owner match, else no token; no default (jaro 2026-12-04 06:28).
- Q2 (FR-009): daemon holds a token per session/task, deletes at end, sweeps on restart (06:29).
- Q3 (FR-012): auto-import the per-daemon token and map it to that daemon's projects, remove the daemon file (06:29). Widened by 06:30 into FR-024 (migrate projects plus token into the registry).
- Q4: daemon image ships `gh` for sessions only; the gh shim gives the session's per-task token; the daemon never runs `gh` (06:29). FR-018 narrowed to web-client reads done by the orchestrator.
- Widening (06:28): reads move to the orchestrator; worktree creation by request; e2e on kind with fake GitHub; image smoke test of every external binary (US6, US7, FR-018 to FR-022).
- Widening (06:30): orchestrator owns the project registry and config; daemon receives work orders (FR-023, FR-024); scope Q5 escalated.
- `KubeSettings.github_tokens` is dead (desktop app removed #2048, only its serde round trip remains): out of scope, deletion a separate chore.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

- M1 (unit, 2026-12-04): `/api/ws` has no sign-in yet, so FR-004's role comes from `ApiOptions::role` (default Owner: the API is loopback-only and whoever connects is the owner); tests serve as Viewer and Operator. `may_write_settings(Role)` in `authz.rs`; new `Access::SettingsWrite` class. Audit actor is `client:<role>` until sign-in names a user.
- M1: token id field on the wire is `token`, not `id` (the request envelope owns `id`); the reply is `github_token_list` (`github_tokens` is the per-daemon reply). contracts/client-api.md updated. Mapping table `project_tokens` keyed by project identity (migration 0002, both dialects); `map_project_token` is server side only, the client control is M4.
- M1: T005's i18n check is a jest test in `apps/client/tests/i18n/catalog.test.ts` (the catalogs live in the client), not a Rust core test. T007's link-level check is covered by the existing `tests/orchestrator/version_mismatch.rs` (production range = PV only, so link behaviour is unchanged); the range is unit-tested on `Registry::claim_within`.
- M1: red and green were written together per behaviour (no separate red run recorded); Playwright T014 written but not run locally: the cloud proxy blocks cdn.playwright.dev, CI runs it.
- M2 (unit, 2026-12-04): the orchestrator sends the very `gh api` requests (same GraphQL documents, REST diff) over HTTP through `GhCli::over(HttpGh)` instead of hand-written REST (plan D3 drift, drift-M2.md): one set of queries and readers for both modes. M3's fake GitHub must serve `POST /graphql`. New refusal reasons `no_github_token`, `github_token_ambiguous`, `token_refused` (401); 403/404 `no_access`, 429 `rate_limited`; the message names the token. Settings (PR status, issues on) still come from the daemon's `Welcome` until M8. A JSON-registry orchestrator (no token store, tests only) still relays the reads to the daemon.
- M2 part 2 (unit, 2026-12-04): review A F1: the daemon names each project's GitHub repository (`ProjectSnapshot.github_repo`, `choose_remote` + SSH alias resolution, cached with the identity); the orchestrator reads it and falls back to the identity's `remote:` form when absent (`serde(default)`). No protocol bump (additive JSON field; equal schema hashes are required at hello anyway). Review B F1: the test daemon's GitHub source is injected as none instead of emptying PATH (process-wide in a parallel test binary).
- M4: registry tables are new (`project_registry`, `project_placements`, migration 0004; 0003 is #1729's enrollment CA), not columns on the existing `projects` table, which holds each daemon's reported projects keyed by daemon (`daemon_id NOT NULL`); the mapping stays in `project_tokens` (0002) and 0004 adds a registry row for every mapped identity, so the M1 mapping moves in without loss and the shipped-version chain test (no table loses rows) holds. A stored empty name is derived from the identity. Requests are `list_project_registry` and `update_project {project, patch}` (reply `project_registry`): `list_projects`/`projects` exist per daemon, and `id` is the envelope's. An invalid git identity or placement is `refused` (no new error code). Placements are entered by daemon id and path in the client; `pick_daemon` is pure in core and used from M5a. contracts/client-api.md updated.
- M5a part 3 (unit, 2026-12-05): merged origin/main into the PR branch. #1729 took PROTOCOL_VERSION 99 (cert renewal), so #2126 work orders move to 100 (MIN_COMPATIBLE stays 97); docs of both kept in version.rs and schema_hash.rs. `worktree` keeps the registry lookup and sends #2061's setup first; dial.rs keeps main's challenge check on `Accepted { .. }`. CI's ws_terminal gap timeout passes locally and M5a does not touch terminal code: flaky, not ours.

## Review rounds

Plan: rounds 1 and 2 done (round 2 CLEAN, table below). Tasks review rounds 1 and 2 done, round 3 pending (orchestrator).

- Spec review round 1 (opus, run by the orchestrator), snapshot 9951c67d:5e761038: CHANGES. F1-F5 MAJOR, F6-F7 MINOR, all fixed in spec.md (F1 FR-017/US5, F2 FR-011 gh shim, F3 FR-001/US1-6, F4 FR-013/US4-3, F5 Out of Scope, F6 FR-004/US1-7, F7 US6/FR-018). 
- Spec review round 2 (sonnet, run by the orchestrator): CHANGES. F1 MAJOR e2e and smoke test inside the feature (FR-021 text, sizing); F2 MAJOR FR-012/FR-024 unified, one migration message, FR-024 governs; F3 US1 scenarios renumbered; F4 FR-022 moved in order; F5 checklist marker note fixed. All fixed in spec.md with Q5 applied. 
- Spec review round 3 (sonnet, run by the orchestrator, diff of 998b199d0): CHANGES. F1 MAJOR milestone order: M1 no longer retires the per-daemon token; its retirement and the `unsupported` refusal (FR-013) moved to M6, after hand-over (M5) and migration, so no milestone regresses. F2 MAJOR: new FR-025 and US4-2/2a define older daemon with upgraded orchestrator and the reverse (capability announced in the hello, old way, no token, no migration, client notice); lockstep NOT relied on, because the daemon is the same binary and image version only for chart sidecars while daemons on other hosts connect over the same link and can lag (checked: values.yaml daemon sidecar image defaults to the orchestrator image; hello carries `protocol_version`); tested in M5 and M7, SC-012. F3 MAJOR: new US8, FR-026, FR-004 extended to project configuration, SC-010/SC-011, US4 test extended to projects and settings. F4 MAJOR: edge cases and FR-024 cover two daemons on one repository, token name collision, two paths one repository, idempotent resumable migration, sessions in flight, stateless daemon restart mid-task. F5 US3 default-rule text removed. F6 checklist updated. F7 FR-012 says outside local mode. All fixed in spec.md. Sizing re-checked: still 10 milestones in 3 sub-epics of 3, 4 and 3; M1 got smaller, M5 to M9 slightly larger but within a milestone each. Round 4 re-review not run: this unit has no Agent tool; the orchestrator must run it.
- Spec review round 4 (sonnet, run by the orchestrator, fix diff 998b199d0..314a9474b): CHANGES. F1 MAJOR FR-013/US4-3/M6 qualified: block and per-daemon requests retired and `unsupported` only for a daemon announcing work-order capability, older daemon keeps them; FR-025 agrees. F2 MINOR FR-025 requires only that the orchestrator knows the capability from the hello, mechanism left to the plan. Fixed in spec.md. Round 5 to be run by the orchestrator.
- Spec review round 5 (sonnet, scoped, run by the orchestrator, fix diff 314a9474b..e2f9e6d96): CLEAN, one MINOR (re-wrap FR-025 to the file's line width), applied, prose only.
- Clarify round 1 (unit): CLEAN, no critical ambiguities; Q1-Q5 already decided by the user, not re-asked. Left to the plan (no spec change): how a daemon is chosen among a project's placements, whether a mid-task restart re-sends the order automatically or asks the user (FR-023 edge case allows either), the migration message format.

- Plan review round 1 (opus, run by the orchestrator), snapshot 074d1510:211df2a9: CHANGES. F1 BLOCKER fixed (new D13: compatible protocol range replaces the exact match in `registry.rs` claim and `link.rs`, M5 red test, M7 pairs; known limit: an already shipped orchestrator still refuses a newer daemon). F2 MAJOR fixed (D7: `LinkVerdict::Accepted { capabilities }`, serde default, core tests both frames). F3 MAJOR fixed (new D14: per-call `GH_TOKEN` on the one `gh` child, residual `/proc/<pid>/environ` same-user exposure recorded in Complexity Tracking; SC-003 scan extended to environ). F4 MAJOR fixed (`gh` install in the daemon image moved to M3, `scripts/image-binaries.list` is new in M3). F5 MAJOR fixed (fake GitHub = `micold-fake-github`, REST plus git smart-HTTP, Pod and Service, `fake-github` Dockerfile target, new chart value `orchestrator.env`, daemon clones through it instead of `file://`; M7 proves per-project token on clone and fetch). F6 MINOR fixed (reuse `SecretToken`, chooser renamed `choose_project_token`/`ProjectTokenChoice`). F7 MINOR fixed (lease 60 s, Complexity Tracking). F8 MINOR fixed (FR-019 and FR-026 rows in Test strategy). All findings verified against the code and held; none declined. Round 2 to be run by the orchestrator.
- Tasks review round 1 (opus, run by the orchestrator), head bd4a702f2: CHANGES. All seven verified against tasks.md and held. F1 BLOCKER fixed: migration is two steps (contracts/migration.md): M6 step 1 uploads projects and token and deletes only the token file; M8 step 2 (`migration/2`, format 2) uploads Jira and review settings; `projects.json` and settings are deleted only in M9 (T070). F2 MAJOR fixed by dropping the client mapping control, FR-005 and US3 from M1 (M1 stays shippable alone: server-side mapping and `choose_project_token` remain as groundwork for M2); the control and SC-001 Playwright test (no daemon connected) are M4 (T030, T032). F3 MAJOR fixed: red jest for the held-tokens view (T052) before T054, en and pl strings in T054. F4 MAJOR fixed: `MIN_COMPATIBLE_PROTOCOL_VERSION` and the range check in `registry.rs`/`link.rs` moved to M1 with a red test, no bump (T007, T012); M5a bumps (T038); research D13 and work-order contract updated. F5 MINOR fixed: red tasks split out (i18n T005, chooser T006, local-mode characterization T017, ambiguity jest T018, mapping jest T030, environ scan T044 before code, Restart jest T069); audit-row assertions in T002 and T043. F6 MINOR fixed: M5 cut into M5a (work order, capability, builder, session from an order; FR-007, FR-019) and M5b (per-task token store, helper, shim, lease, sweep; FR-008-011, SC-002-004); 11 milestones, sub-epic membership unchanged (B holds M4, M5a, M5b, M6, M7; issue bodies carry only `Refs #2126`, titles' ranges stay true, so no issue edit). F7 MINOR fixed: file paths and story labels added to the named tasks. Tasks renumbered T001-T077. Round 2 to be run by the orchestrator.
- Tasks review round 2 (sonnet, run by the orchestrator, fix diff bd4a702f2..1846d9632): CHANGES. F1 MAJOR fixed: M1 red test can't go green with MIN = PV, so T007 uses injectable bounds `(PV-1, PV)` plus production bounds (PV accepted, PV-1 `NeedsUpdate`); PV-1 acceptance moved to M5a (T036, T038 keeps MIN at the old value); plan.md M1/M5a cells updated; research D13 false claim dropped (the M5a orchestrator accepts M1-M4 daemons; an M1-M4 orchestrator still refuses an M5a daemon). F2 MINOR fixed: M9 deletes `projects.json` and settings when step 2 is recorded confirmed (persisted) and the daemon is stateless, checked at startup and on confirmation; T067 case for a daemon confirmed under M8 then upgraded; contracts/migration.md steps 2 and 4 aligned. Round 3 to be run by the orchestrator.

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| spec | 5 | design | e2f9e6d96b2ab3ec9d08e62a4fe01def0fbc0120 | 314a9474b..e2f9e6d96 | CLEAN: one MINOR (FR-025 re-wrap) applied |
| plan | 2 | design | 4e236238591d60dcfbe0cc7596f0aab70869066b | 211df2a90..4e2362385 | CLEAN: two MINOR applied (Round column restored, FR-002 same-user environ residual in spec) |
| tasks | 3 | 2131 | d29805ed9e434cfb271911b394b17e2a6563fb11 | 1846d9632:d29805ed9 | CLEAN (sonnet, scoped) |
| A code-review | 1 | 2136 | 3043115105bea1f1abd445f2506d0c2b74e39b5c | 691ab4bf404c14cba9226aefb2e342249214a6ca:3043115105bea1f1abd445f2506d0c2b74e39b5c | CLEAN 3 MINOR (remove audit order, tmp files and racing replace, concurrent add): all fixed in 35fdfbad79040271a659eae4fa32cd7c85ba2e13 |
| B conformance | 1 | 2136 | 3043115105bea1f1abd445f2506d0c2b74e39b5c | 691ab4bf404c14cba9226aefb2e342249214a6ca:3043115105bea1f1abd445f2506d0c2b74e39b5c | CHANGES F1 drift-M1.md, F2 cycle-log red proven (Rust compile-red exception), F3 T005/T007 edited: fixed in 35fdfbad79040271a659eae4fa32cd7c85ba2e13; F4 Playwright left to CI; round 2 pending |
| code-review-A | 2 | 2136 | 35fdfbad79040271a659eae4fa32cd7c85ba2e13 | 3043115105..35fdfbad7 | CLEAN: scoped (sonnet), A F1-F3 MINOR resolved |
| conformance-B | 2 | 2136 | 35fdfbad79040271a659eae4fa32cd7c85ba2e13 | 3043115105..35fdfbad7 | CLEAN: scoped (sonnet), B F1-F3 resolved, F4 Playwright left to CI |
| merge-resolution | 3 | 2136 | 2825409bfb33295a669bf3c54940f5ae32c1dd44 | 2825409bf^1..2825409bf | CLEAN: scoped (sonnet), conflict resolution in directory.rs; 1 MINOR pre-existing duplicate i18n keys |
| A code-review | 1 | M2 | c590581386af12b0ae22e8609c8cb2456adcb8c8 | 4a9cc7e42011c2d99358add2275a4a55cc38cce4:c590581386af12b0ae22e8609c8cb2456adcb8c8 | CHANGES F1 MAJOR repo from identity only (override, SSH alias, origin off GitHub): fixed, ProjectSnapshot.github_repo; F2 MINOR 404 latch: fixed, last request's status; F3 MINOR base_url duplicate: fixed, ApiBase::as_str; scoped round 2 pending (orchestrator) |
| B conformance | 1 | M2 | c590581386af12b0ae22e8609c8cb2456adcb8c8 | 4a9cc7e42011c2d99358add2275a4a55cc38cce4:c590581386af12b0ae22e8609c8cb2456adcb8c8 | CLEAN F1 MINOR no gh on PATH: test daemon's GitHub source injected None (PATH is process-wide) |
| code-review-A | 2 | 2138 | 6ba998a4af315c8221b595c316b77c37e92b2d0e | c590581386..6ba998a4a | CLEAN: scoped (sonnet), A F1 MAJOR and F2-F3 MINOR resolved, B F1 MINOR resolved |
| A code-review | 1 | M3 | 6e77b5360 | M3 part 1 diff | CHANGES A1 daemon log "command not found" (SC-008), A2 client replies hold no value, A3 haystacks non-empty, A5 identity from snapshot: fixed; A4 FR-021 rest recorded as follow-up (T058, T074, T075) |
| B conformance | 1 | M3 | 6e77b5360 | M3 part 1 diff | CHANGES B1 MAJOR fake-github manifest moved from helm ci/ (chart-check feeds ci/*.yaml as values) to deploy/e2e/, references updated; B2 fake request size cap 64 MiB and 30 s read timeout; B3 image-smoke keeps stderr; B4 image_binaries tolerates whitespace: all fixed; round 2 pending (orchestrator) |

- M4 reviews (run by the orchestrator on 4a4ed19e8..0eedceaca): A (code-review, opus) CLEAN with minors, B (conformance, sonnet) CHANGES. All fixed in part 2: A-F1 token-exists check moved inside `SqlProjectStore::update`'s write transaction (`RowUpdate::UnknownToken`), used by `map` and `update_project`; A-F3 `token.mapped` audited only when the mapping changes; B-F1 MAJOR `repository_url` (https/ssh/git/`git@host:path` only, no credentials, control chars, whitespace, leading `-`, `ext::`) and `default_branch` (no leading `-`, whitespace, control chars) validated, `refused`, integration cases added incl. a URL with credentials; B-F2 `project.updated` audit row (identity, field names only); A-F2/B-F3 doc comments in RealOrchestratorApi.ts restored; B-F4 placements capped (64, daemon 128, path 1024 chars), empty path kept and documented in contracts/client-api.md.
- M4 part 3: merged origin/main into PR #2144 (main shipped #1729's migration 0003 enrollment CA). M4 migration renumbered to 0004 (both dialects); v0003.sql fixtures are main's, M4 seed moved to new v0004.sql on top of them; M4 backfill test now seeds at version 3; both migration tests kept; ledger/contract conflicts kept both sides; T063 future migration now 0005. Scoped gate: fmt, clippy -D warnings (core, daemon), daemon + core tests.
- Sub-epic D design (snapshot d501e681:d60a4695): no review run, the unit had no Agent tool in this cloud thread; review owed before M11.
- Sub-epic D design review round 1 (fresh reviewer via the coordinator): CHANGES, 5 major / 3 minor (cgroup delegation per runtime, rootless install, storage announce rule, remote scan, reuse #1729 tokens, time bound, M12 deps, Delegate); all fixed.

- M5b review A (code-review high, opus, run by the orchestrator), round 1, snapshot 1cc869b3b09f5601e3ef44d6d825714df28812d5:f013855b94f0ed24bdd8e16f766fb81646b8af6e: 1 BLOCKER, 7 MAJOR; all verified against the code and fixed, none declined. F1 BLOCKER and F8: the socket path is `<root>/micold-tasks-<uid>/<pid>-<n>/t<k>/sock` (a numbered directory per task: short and injective; a path over 107 bytes is refused with a message); test with real UUID ids under a `/run/user/1000`-length root. F2: `task_env` has no insteadOf (`git_env_with_helper_rewriting`), the create's rewrites only with a token and `git.ssh_to_https`. F3: `work_orders::TaskEnd` drop guard in `server.rs` ends the task on every way out (kept only when a session was created), the orchestrator sends `EndTask` after a worktree order, `Handovers` keep a note until its task ends (a clone's 30 minutes, as no end is reported). F4: end by own TaskId (the `ops` `end_task_at` is gone), `begin_session_task` refuses a directory a live task is in. F5: sweep only dead-pid directories. F6: `MICOLD_TASK_HOST` checked by the shim. F7: `#[cfg(unix)]` on the announcement. Fixed, code changed: a scoped round 2 is due from the orchestrator on the fix diff.
- M5b review B (conformance, sonnet, run by the orchestrator), round 1, same snapshot: 3 MAJOR, 1 MINOR; all fixed. F1: M5b section in `tdd/cycle-log.md` (red runs of the fixes, the exception for the original build). F2: `drift-M5b.md` lists every file beyond the task lines, `plan-drift.sh` reports none. F3: `ws_clone_token::a_changed_token_is_told_to_the_daemon_with_its_work_and_to_no_other` (FR-008; `TaskTokens::messages`) and the no-socket-directory-left assert in `ws_worktree_token`; the two-project session over the link is not built (the orchestrator sends no session orders until M6) and T048 says so. F4: T048 reworded. Docs and tests only for B, but A's fixes changed code: B does not re-run (no BLOCKER or MAJOR of B's own is open).

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M6 part 1 (2026-12-05, unit on branch claude/project-thread-61txfj, draft PR in the PR table). Done and committed: T057a (location work orders for sessions, `EndTask` with the last session of a location, two-project session test over `/api/ws`), T057b (session shells get the task env and SSH-to-HTTPS rewrite), T057c (worktree private-submodule test kept green), FR-013 refusal `github_tokens_moved` for capable daemons (daemon side and client key), and the pure core `micold-core/src/migration.rs` (T049: merge by identity, placements, token keep/rename, retry-is-a-no-op property test). drift-M6.md lists what differs. Next, in order:
1. T051/T054 held tokens: protocol bump 103 -> 104 (pins: `crates/micold-core/tests/schema_hash.rs` FEATURE_026 constant and hash, `attach_discovery.rs`, `documentation_is_not_read.rs`); `ClientMsg::ListHeldTokens {req}` / `DaemonMsg::HeldTokens {req, tokens}` answered from `TaskTokens::held()`; daemon capability `held-tokens/1`; `RequestBody::GetHeldTokens {daemon}` -> `ServerBody::HeldTokens {tokens:[{name,project,task}]}` (classify: read, daemon scope); `unsupported` for a daemon without it; un-ignore the two `ws_session_token` held-token tests (already written, red for the right reason); regenerate TS (`scripts/api-types.sh`), `RealOrchestratorApi.getHeldTokens`, mock, client view (T052 jest first) in `DaemonSettingsSection` replacing `GithubTokens` for a daemon with `work-order/1` (show `refusal.githubTokensMoved`-style notice and the held list; older daemon: block plus "per-project tokens need a newer daemon").
2. T050/T053/T057 migration, orchestrator-driven over a `Conversation` (not link control frames): `ClientMsg::MigrationStart {req, format}` -> `DaemonMsg::MigrationUpload {req, upload}` (or `OperationOk(Ack)` when step 1 is recorded done) -> `ClientMsg::MigrationAck {req, ack}` -> `DaemonMsg::MigrationComplete {req, migration_id}` -> `ClientMsg::MigrationConfirmed {req, migration_id}` (daemon deletes the token file and marker, writes `<data_dir>/migration-1.confirmed`, answers `OperationOk`); `MigrationFailed {migration_id, code}` keeps files. Same protocol bump as step 1. Daemon announces `migration/1`. Orchestrator: migration 0006 `migrations(tenant_id, migration_id, daemon_id, state, project_ids, token_name, renamed)` both dialects plus seeds `tests/fixtures/orchestrator/{sqlite,postgres}/v0006.sql` (chain test needs a row in every table); `orchestrator/migrate_daemon.rs` imports with `micold_core::migration::plan` through `TokenService` (`add`, `update_project` placements, `map`), answering a retry from the ledger; a watcher spawned in `serve_all` beside the API on `shared.changed()` runs it once per daemon link with both capabilities. Tests: link cut at each step, two daemons on one repository, sessions in flight, token file gone only after confirmation, `projects.json` kept.
3. T055 client migration notice (en, pl, jest), T056 docs (user guide note, `daemon-configuration.md`).
4. Full gate (`scripts/gate.sh`), reviews A and B by the orchestrator (this unit has no Agent tool), PR body update.

## Follow-ups not done

- FR-021 parts not in M3 (live script issue list, worktree from an issue, cross-project token isolation): T058 (B e2e: per-project token on clone and fetch, worktree from an issue), T074 (full FR-021) and T075 (live issue-list probe) cover them; M3 asserts the A-side flow only.
- "could not read GitHub issues: gh: command not found" is a separate bug, handled elsewhere.
- M6: a session order's task lives until `EndTask` (no orchestrator path sends session orders yet); when M6 sends them it must send `EndTask` as the session ends, and the daemon's lease alone does not end a held task (every frame renews it).
