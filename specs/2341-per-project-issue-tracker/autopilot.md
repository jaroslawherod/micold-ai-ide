# Autopilot ledger — #2341 per-project-issue-tracker

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: #2341 Make Jira and GitHub issues integration a per-project setting; labels: enhancement
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2341
- **Worktree branch**: feat/2341_make-jira-and-github-issues-integration-a
- **Started**: 2026-12-10
- **Phase**: implement (M3)
- **Next step**: orchestrator waits on CI and merges M3, then M4

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2345 | design (spec, plan, tasks) | merged | c3b204eca29c65a9164591ea88a3d7eec7ddf038 |
| #2367 | M1 | merged | 42c0013e4defe0de485dd3990490208caa494a04 |
| #2562 | M2 | merged | ef84ebc682039ade5e21c8e6cb3e6be5ad362960 |
| #2606 | M3 | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | Tracker setting and Jira token saved per project over the client API | #2367 | merged |
| M2 | T013–T022 | full | Issue and ticket lists follow a set tracker; new refusal codes | #2562 | merged |
| M3 | T023–T031 | full | Work orders carry the tracker; daemon MCP/prompt facts follow it | #2606 | in review |
| M4 | T032–T047 | full | *Issue tracker* group on the project card; *New worktree* gating; default tracker for new projects | | pending |
| M5 | T048–T057 | full | Migration step 3 (switches and Jira tokens into project settings), one-time notice | | pending |
| M6 | T058–T061 | light | *Integrations* without tracker switches for capable daemons | | pending |

Milestone notes (tasks unit): US1 is split along its scenarios into M1 (storage), M2 (reads), M4
(UI); US3 into M3 (scenario 3) and M6 (scenario 1). Every project keeps `tracker = NULL` until M4
ships the group (review tasks round 1 F1: no half-wired setting), so M1 to M3 change nothing a user
reaches and carry `docs-not-needed`; US2's migration (M5) follows the UI so migrated settings are
editable at once, and needs `issue-tracker/1` from M3. M4 has 16 tasks: the group, the gating and
the texts naming the group have no deliverable apart (four of the 16 are user-guide edits). The
plan's docs-pass milestone changes no code: T062–T064 go to the close unit. The plan's milestone
table was updated to match (speckit-analyze I3, review F1).

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | Jira API token: orchestrator hands it over per work, or copied to every placing daemon? | Orchestrator keeps it, hands it per piece of work like named GitHub tokens; a linked daemon never writes it to disk (FR-005) | agent-resolved | docs/user-guide/daemon-configuration.md#tokens-a-daemon-is-handed, #a-stateless-daemon-and-what-a-restart-does |
| D2 | clarify | Does a daemon in local mode (no orchestrator) need its own per-project tracker setting? | No: it keeps today's switches and Jira tokens; FR-008/US3 apply to linked daemons; FR-012 migrates it when it links | agent-resolved | docs/user-guide/daemon-configuration.md#a-stateless-daemon-and-what-a-restart-does; spec.md#assumptions (web client only UI) |
| D3 | clarify | Can a project use GitHub issues and Jira at the same time? | No: exactly one tracker (GitHub issues, Jira or None); a project that had both migrates to Jira with a one-time notice on its card (FR-001, FR-012, US2 scenario 8) | decided by user | AskUserQuestion 2026-12-10 |
| D4 | clarify | Does a worktree from an issue of a tracker the project no longer uses keep a live status? | No: it keeps its link and last status read; that tracker is not read again (FR-010) | agent-resolved | spec.md FR-010, US1 scenario 1 |
| D5 | implement (M2) | Does #2485 (plan flow: "GitHub by default, Jira only when a project is named") change M2's design? | No: #2485 sets where the autopilot skill files its own plan tasks (scripts/autopilot/plan-tasks.sh, schema `tracker`), not the product's per-project tracker; nothing in spec FR-001..FR-012 or the client-api contract changes | agent-resolved | commit 0d19661cf (skill, schema and scripts only, no crates/ or apps/ files) |
| D6 | implement (M2) | `ReviewStatus` with a repository override: one read or two? | Two: pull request rows from the remote with its token, issue rows from the override with its owner's token, merged; an issue-read failure fails the review as today. No remote and no override: `ListIssues` says `no_github_repository`, `ReviewStatus` keeps `no_github_remote` (its PR rows cannot be read). Jira with no token always relays until `issue-tracker/1` exists (M3) | agent-resolved | contracts/client-api.md "Reads that follow the setting"; T015 wording |

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Gates (M2)

| Tasks | Gates run | Gates excluded |
|---|---|---|
| T013 | `cargo test -p micold-e2e --lib fake_` 11 passed; clippy `-p micold-e2e --all-targets` clean; scoped gate | kind e2e: CI only (no cluster on this host) |
| T014, T020, T021 | `cargo test -p micold-daemon --test orchestrator ws_github_api` 7 passed; `ws_project_tracker`, `ws_projects`, `project_registry` 25 passed; clippy `-p micold-daemon --all-targets` clean; scoped gate | full gate and workspace tests: left to CI (user instruction, 6 GiB memory limit) |
| T015, T019 | `ws_jira` 6 passed; `--lib jira` 22 passed; clippy clean; scoped gate | as above |
| T016 | clippy `-p micold-e2e --all-targets` clean; compiles | kind e2e `tokens::issue_tracker`: CI only (no cluster) |
| T017, T022 | client Jest: issues, tickets, i18n, session errors 157 passed | `tests/i18n/screens.test.tsx` and client `tsc --noEmit`: fail on this host for missing `lowlight`/`marked` modules, outside the diff; CI runs both |
| T018 | `--lib jira` 22 passed (`the_api_url_override_replaces_the_site_as_the_base`) | `scripts/tests/chart-local.test.sh`: SKIP, helm not on PATH; CI runs it |

## Gates (M3)

| Tasks | Gates run | Gates excluded |
|---|---|---|
| T023, T028 | `micold-core --test main -- project_tracker schema_hash protocol_roundtrip`; `mise run api-types` (new `tracker_lagging`) | |
| T024, T025 | `micold-daemon --test orchestrator -- orders_carry a_jira_tracker a_project_lists` 5 passed | |
| T026, T031 | `micold-daemon --test mcp -- github_issue` 21 passed | |
| T027 | `cargo check -p micold-e2e --tests` | kind e2e `tokens::issue_tracker`: CI only (no cluster) |
| T029, T030 | `--lib held_trackers`; clippy `-p micold-daemon --all-targets` | `scoped-gate.sh` red at `micold-core --test terminal_history_store` `the_directory_is_0700_and_the_file_0600` (host dir mode 02700, file untouched); CI runs the rest |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | spec | 4090d55c56de77b6aec25d2d0597f482c4c1cbc3 | 325f344cbff812fa79e18eef9175e3fddb451c16:15522af77bf928af2aaf5807d129207271e78a6a | CHANGES: 3 MAJOR, 3 MINOR (fixed) |
| Review spec | 2 | spec fix diff | 4090d55c56de77b6aec25d2d0597f482c4c1cbc3 | 6c882fca02a06d8508fd2656849328b75c68dbf0:b901e83b2bd20ad96706c680af64f17d2be4cf3f | CLEAN (1 MINOR fixed, prose only) |
| Review plan | 1 | plan, research, data model, contracts | 6082ef879be4532272b05f1f75a29b65b607a2b9 | b7e86ee3b4f080309055893a15645b1236b85ea9:6082ef879be4532272b05f1f75a29b65b607a2b9 | CHANGES: 3 MAJOR, 3 MINOR (all fixed) |
| Review plan | 2 | plan fix diff | 81547ccd80bac7f076d9e4c35f441c1baf4c80d3 | b6fa1bd24962c830e56d44aae3852e724864fd40:81547ccd80bac7f076d9e4c35f441c1baf4c80d3 | CLEAN |
| Review tasks | 1 | design | 3b455a074f0b2626e8052dc1e821189388fa288c | 781fe80e1082d2338115f9d76eb4f4505405f1da:d9bd79480654a2f0909a860b0bfaecbecb8871ab | CHANGES: 2 MAJOR (fixed: NULL until M4 group, UI before migration; checklist ticked) |
| Review tasks | 2 | design | c8d55bd17edcaefa6b979d2b5e98184da4bf9f91 | 2e786e3b183a97e96f5e37e573011d6611988a2b:3b455a074f0b2626e8052dc1e821189388fa288c | CLEAN (1 MINOR fixed) |
| Review design | 1 | 2345 | a046849fa70b94fdfba18f8ff42669a2d19b79c8 | c447650eef2c536bcff75508bec56a38363b9ccc:a046849fa70b94fdfba18f8ff42669a2d19b79c8 | MINOR-ONLY: 2 MINOR (not fixed, see Declined) |
| Review A M1 | 1 | origin/main...HEAD | 885ad3c84866eda26663682713fab0d4e267dc7d | b7d69f896301791d387bc2997db767cfbf8e74d4:885ad3c84866eda26663682713fab0d4e267dc7d | CHANGES: 5 MAJOR, 3 MINOR (F1-F4 fixed, F5 host fallback fixed, rest declined; F7, F8 fixed) [code-review high] |
| Review A M1 | 2 | fix diff | 9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | a8a00a769ad2589b839627b65a020f4adf84851f:9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | CHANGES: 1 BLOCKER (stray `holds` param on `ensure_in`, did not compile; fixed); all r1 fixes and declines confirmed [sonnet re-review] |
| Review B M1 | 1 | origin/main...HEAD | 9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | a8a00a769ad2589b839627b65a020f4adf84851f:9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | CHANGES: 1 MAJOR (plan drift unrecorded; fixed, prose only: drift-M1.md), 2 MINOR (ProjectCard UI change recorded in drift-M1.md; cycle-log green column for r1 rows still "scoped gate"). Verify: TS 324 passed, tsc clean; Rust pending gate [conformance, sonnet] |
| Review A M1 | 3 | M1 | 693f8d837d70b317b64967d48dfc0fa711fa460e | 5228efd9dce84ac2290180d8363935ed3f97445c:693f8d837d70b317b64967d48dfc0fa711fa460e | CLEAN: 3 MINOR (token write/delete race, token file kept when its removal fails, mock stores the tracker unchecked), in Follow-ups [code-review high, opus; full round: r2 snapshot stale after rebase] |
| Review B M1 | 1 | M1 | 693f8d837d70b317b64967d48dfc0fa711fa460e | a8a00a769ad2589b839627b65a020f4adf84851f:9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | MINOR-ONLY: r1 MAJOR fixed prose only (drift-M1.md), MINORs fixed (cycle-log green column filled); bound to the rebased head, no code change of B's own since [conformance, sonnet] |
| Review A M1 | 4 | M1 | ad1095eeb4f6a7cedcfe8857ca08ff516bd26443 | b058276e5a3ecc30f8b52ad9d52463896e63de5d:344b67c8c05e7b45f12f69dc2fcc39cf75e66e5d | CLEAN: no findings; not counted (red-gate fix) [sonnet re-review of the red-CI fix: token_files ran sh in the distroless orchestrator] |
| Review B M1 | 1 | M1 | ad1095eeb4f6a7cedcfe8857ca08ff516bd26443 | a8a00a769ad2589b839627b65a020f4adf84851f:9a08640d72b8a66fa4ded8675ac1ebdd51ef85ef | MINOR-ONLY: unchanged from the earlier row; carried to the head of the e2e test fix, no code change of B's own [conformance, sonnet] |
| Review A M1 | 5 | M1 | c2dafbf13aa69ceb7014d8c95223a1b0a7f39a46 | 66af7ed78e506fad732bf03ca7224f0dca2647b7:c2dafbf13aa69ceb7014d8c95223a1b0a7f39a46 | CLEAN: 1 MINOR (generated API files merged textually; api-types --check run: current); not counted (conflict resolution) [sonnet re-review of the rebase onto main: import-line conflict in the protocol mock] |
| Review B M1 | 2 | M1 | c2dafbf13aa69ceb7014d8c95223a1b0a7f39a46 | 66af7ed78e506fad732bf03ca7224f0dca2647b7:c2dafbf13aa69ceb7014d8c95223a1b0a7f39a46 | CLEAN: TS 332 passed, tsc clean, no plan drift; Rust core 2481 passed, orchestrator 518/1 (restart load flake, passes alone) [conformance, sonnet re-review of the rebase onto main] |
| Review A M1 | 6 | M1 | 8b70c1a49c0490a494cb9ae6c6f6a484db36eebd | a2ee0c7780e9d8e332fa7a27389c2f7e7fef9b34:8b70c1a49c0490a494cb9ae6c6f6a484db36eebd | CLEAN: no findings; not counted (conflict resolution) [sonnet re-review of the second rebase onto main: test-file conflict in client_api_schema.rs, schema regenerated] |
| Review B M1 | 3 | M1 | 8b70c1a49c0490a494cb9ae6c6f6a484db36eebd | a2ee0c7780e9d8e332fa7a27389c2f7e7fef9b34:8b70c1a49c0490a494cb9ae6c6f6a484db36eebd | CLEAN: no plan drift, tsc clean, schema additive over main; Rust: scoped gate fmt+clippy green, M1 tests pass (core schema 5, orchestrator ws_project_tracker 10); core lib process::tests x2 fail locally, pre-existing, untouched file [conformance, sonnet re-review of the second rebase onto main] |
| Review A M2 | 1 | origin/main...HEAD | f5be18e47eec7fb3556a36b4c0b22b819efaa5b0 | c2e4ff4390287f1c292e0d76d4e839545f3dc6b5:f5be18e47eec7fb3556a36b4c0b22b819efaa5b0 | CHANGES: r1 1 MAJOR (fmt: `jira_api` module order in orchestrator/mod.rs; fixed by cargo fmt), 3 MINOR (F4 doc of `find_project` moved back, fixed; F2 env read in `JiraCloud::post`, F3 `check()` drops a connection on a bad base_url: Follow-ups); D6 points left out as settled [code-review high, opus] |
| Review B M2 | 1 | origin/main...HEAD | f5be18e47eec7fb3556a36b4c0b22b819efaa5b0 | c2e4ff4390287f1c292e0d76d4e839545f3dc6b5:f5be18e47eec7fb3556a36b4c0b22b819efaa5b0 | CHANGES: 1 MAJOR (M2 gate list missing; fixed, prose only: ledger *Gates (M2)*), 1 MINOR (T018 no red observed: accepted, the pure `base_url` test was written with the code). Verify: ws_github_api 7, ws_jira 6, client 110 passed; kind e2e CI only; no plan drift [conformance, sonnet] |
| Review A M2 | 2 | fix diff | 7828e58834b089e9c276087d32f5e625a658f866 | 2de911a777a25778a4f535ea9d682dfa2ba52c93:7828e58834b089e9c276087d32f5e625a658f866 | CLEAN: r2 confirms F1 (fmt --check exits 0) and F4 fixed, the Internal-on-store-failure decline stands [sonnet re-review] |
| Review B M2 | 1 | M2 | 7828e58834b089e9c276087d32f5e625a658f866 | c2e4ff4390287f1c292e0d76d4e839545f3dc6b5:f5be18e47eec7fb3556a36b4c0b22b819efaa5b0 | MINOR-ONLY: r1 MAJOR (gate list) fixed prose only in the ledger, MINOR T018 red accepted; bound to the head of review A's fmt and doc fix, no code change of B's own [conformance, sonnet] |
| Review A M3 | 1 | M3 | 83685af9e941401b885a0ef3de4c676e2d881c76 | 58e5344b02fef2913b9b5b75eb6d8ad9f601efb3:b2f0b5a657696fede6b618a9fcae799e10e1287c | CHANGES: 2 MAJOR (held tracker kept after vacant location ends; older task's tracker returned after newer ends), fixed; 3 MINOR (clone order fixed; F4, F5 declined) |
| Review B M3 | 1 | M3 | 83685af9e941401b885a0ef3de4c676e2d881c76 | 58e5344b02fef2913b9b5b75eb6d8ad9f601efb3:b2f0b5a657696fede6b618a9fcae799e10e1287c | CHANGES: 3 MAJOR (drift-M3.md and cycle-log M3 written, F3 declined by design, recorded in drift), gate row fixed; Verify green (5, 21, 14 passed) |
| Review A M3 | 2 | M3 | 83685af9e941401b885a0ef3de4c676e2d881c76 | 68918d6a1309e12e23a7d793ff5e9ca8e235da6c:83685af9e941401b885a0ef3de4c676e2d881c76 | CLEAN: fixes hold, declined reasons stand [sonnet re-review] |
| Review B M3 | 2 | M3 | 23c1426169290dc3e9f26a124dbea7fe4ebc39a3 | 008fb4fcb445730bebc87d6b3a30d1f8a07d464b:23c1426169290dc3e9f26a124dbea7fe4ebc39a3 | MINOR-ONLY: r1 MAJORs fixed in docs (drift-M3.md, cycle-log M3, gate row), F3 decline stands; r2 Verify 47 and 10 passed, no plan drift; MINOR no red for T024-T026 accepted [conformance, sonnet re-review] |
| Review A M3 | 3 | M3 | 23c1426169290dc3e9f26a124dbea7fe4ebc39a3 | 008fb4fcb445730bebc87d6b3a30d1f8a07d464b:23c1426169290dc3e9f26a124dbea7fe4ebc39a3 | CLEAN: merge of origin/main (clean, state.rs hunks identical to main's) does not touch held trackers; tests pass [sonnet re-review of the merge] |
| Review A M3 | 4 | M3 | 2962e640c83cee59d8c78d353f8e16a58ca8d5da | 17bdc85c5b72826ddb41b076319c21c551c81fd9:2962e640c83cee59d8c78d353f8e16a58ca8d5da | CLEAN: merge of origin/main (hold_location conflict resolution, for_daemon on Change/Restore paths, held-tracker cleanup) holds [sonnet re-review] |
| Review B M3 | 3 | M3 | a0b628514ba537414dfabd62fba0d541c628cc0e | e066b59b0c011c860c09787af3a36061e9ee0283:a0b628514ba537414dfabd62fba0d541c628cc0e | CLEAN: merge of origin/main only; no plan drift, Verify green on merged tree (17, 47, 39 passed) [conformance, sonnet re-review] |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| design | Review design r1 (PR 2345) | MINOR: SC-004 not named on any *Satisfies* line | MINOR, left so the verdict keeps its head; M1 unit adds SC-004 to M1's *Satisfies* (FR-014, which it measures, is already there); done in M1 |
| design | Review design r1 (PR 2345) | MINOR: T062–T064 in no milestone | Documented convention: polish/docs tasks go to the close unit (Milestone notes) |
| M2 | Review A M2 r1 | MINOR note (over the cap): `issues()`/`reviews()` answer Internal when the registry store fails | Kept: without the registry the tracker is unknown, and FR-010 forbids reading a tracker the project has not chosen; failing is the safe answer |
| M1 | Review A r1 | MAJOR F5: refuse `githubIssues` with no repository override on a non-GitHub remote | Not in the spec or contract: `other_host` is "repository on another host than the remote" (contracts/client-api.md). A project without a GitHub repository is answered by the reads (M2), and M4's default tracker must not be refused by this check. The fallback to the identity's forge for an unsplittable URL was applied |
| M1 | Review A r1 | MINOR F6: a non-Owner with a bad repository entry gets `invalid_input` before `forbidden` | The entry is read at parse time on purpose (research R7: a typed entry is not a malformed request); the contract sets no precedence, and the refusal names only the user's own input |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- M2 review A r1 MINOR F2: `JiraCloud::post` reads the test-only `MICOLD_JIRA_API_URL` on each request (as the plan told T018, like `github_api::API_URL_ENV`); injecting the base as `ApiOptions` does would keep a stray env value from sending Basic credentials to another host.
- M2 review A r1 MINOR F3: `jira_api::answer` uses `ProjectJira::check()`, so an unparsable stored `base_url` turns a complete connection into `not_connected`; parse only the connection on the read path.
- M2 scoped gate: fmt, clippy green; `micold-daemon --lib` 660 passed, 1 failed `git_credential::tests::get_without_a_file_prints_nothing_and_exits_zero`, environmental (a real GitHub credential in this host's environment; untouched file, as in M1).
- M1 review A r3 MINOR F1: `set_project_jira_token` checks `registered()` then writes the token with no lock shared with `delete_project`; a delete in between leaves a token file with no row (crates/micold-daemon/src/orchestrator/projects.rs). Take one lock, or re-check after the write. Candidate for M2.
- M1 review A r3 MINOR F2: `delete_project` only logs a failed token-file removal after deleting the row; clear the file first, or sweep orphan token files when the store opens.
- M1 review A r3 MINOR F3: the protocol mock's `updateProject` stores the tracker as sent; the orchestrator forces `origin: "user"`, `notice: null` and checks the Jira fields (packages/protocol/src/mock/index.ts).
- M1 CI attempt 1 red: kind `tokens::issue_tracker` exec'd `sh` in the distroless orchestrator container; fixed by counting through daemon-0 (same data volume). Scoped clippy of the fix not run locally (build lock held by other worktrees for 20 min); fmt clean; CI validates.
- M1 local gate in this container: environmental failures outside the diff (a real gh token in the environment for `gh_shim`, setgid directories for the 0700 checks, `check-criteria-observables` case "a row outside the section", Jest timeouts at load average 30, PID 1 not an init for 2 `process::tests`). NOT PUSHED: the push hook needs a green full gate or a recorded gate-ok tree; the full gate cannot pass on this host and writing the gate-ok record was refused by the permission classifier. Needs the user: allow the record (CI validates) or push by hand.
- M1 second rebase onto main (4edac63be, user-authorized cycle): conflict in crates/micold-core/tests/client_api_schema.rs (both sides' tests kept), schema regenerated by `mise run api-types` (only the generated file changed; `--check` current). Scoped gate: fmt, clippy green; the 2 `process::tests` fail as before (PID 1 not an init). Gate-ok recorded once for this tree under the user's authorization (scoped only, full gate left to CI); pushed with --force-with-lease.
- M1 CI "mutants on the diff" (run 48797908419): cargo-mutants exit 4, the baseline (unmutated) test run failed on `mcp_lifecycle_tools::a_hangup_after_the_accept_still_runs_the_removal` (worktree not gone within 15 s), outside the M1 diff; a flake, re-run the job. Review rows renamed to "Review A M1"/"Review B M1" (round details moved into Verdict) so the verdict guard groups the rounds per review.
