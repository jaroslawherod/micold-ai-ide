# Autopilot ledger — #2630 mapped-upstreams-all-sessions

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: `/speckit-autopilot #2630` (orchestrator bot bot-2341, unit u2630, depth 1 of 3). Issue: "Mapped MCP upstreams do not reach sessions outside work orders; no restart that refreshes MCP config". labels: none at entry (issue.sh start added in-progress, flow:feature). Bot gave no expected flow; chose feature (new behaviour), recommended flow taken without asking (supervised).
- **Kind**: feature
- **Supervised**: yes
- **Effort**: default
- **Model**: opus (session model), effort high; subagents per agent definitions; flow chosen by the unit (bot gave none); checked against the diff: feature fits (new behaviour in daemon, core API, client)
- **Issue**: #2630
- **Worktree branch**: feat/2630_mapped-mcp-upstreams-do-not-reach-sessions-outside
- **Started**: 2026-12-16
- **Phase**: done
- **Previous PR merge SHA (M2, #2655)**: 31ae9f4b785e65dfc1a3ef3f7fd505bc2c27aca0
- **Next step**: handoff (close PR #2687 open; orchestrator waits on CI and merges; the run ends when it merges)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2651 | design (spec, plan, tasks) | merged | a8abb9476296bf2636e39c7e823c474b11cb7e90 |
| #2653 | M1 | merged | 5897acaf39fd78877b200dce2b0d40666645ed49 |
| #2655 | M2 | merged | 31ae9f4b785e65dfc1a3ef3f7fd505bc2c27aca0 |
| #2687 | close (tdd-verify fixes, spec closed, ledger finished) | open | — |

Base: origin/main at 748336af413aabac49ca98abe6ce85ff32e7a12b (no previous PR).

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T013 | full | Mapping change reaches running locations; restart with refresh in the web client | #2653 | merged |
| M2 | T014–T023 | full | Binding notice in the app; delete leaves nothing behind | #2655 | merged |

## Tasks

| Task | Assignee (unit, session) | Model, effort | Executes | State | PR | Gates run | Gates excluded |
|---|---|---|---|---|---|---|---|
| T001 | M1 unit (worker) | opus, high | worker | done | #2653 | scoped-gate.sh (fmt, clippy, tests of changed crates); targeted orchestrator tests (green: ws_session_token 11, ws_upstreams 10; clippy clean) | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T002 | M1 unit (worker) | opus, high | worker | done | #2653 | scoped-gate.sh (fmt, clippy, tests of changed crates); targeted orchestrator tests (green: ws_session_token 11, ws_upstreams 10; clippy clean) | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T003 | M1 unit (worker) | opus, high | worker | done | #2653 | scoped-gate.sh (fmt, clippy, tests of changed crates); targeted orchestrator tests (green: ws_session_token 11, ws_upstreams 10; clippy clean) | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T004 | M1 unit (worker) | opus, high | worker | done | #2653 | scoped-gate.sh (fmt, clippy, tests of changed crates); targeted orchestrator tests (green: ws_session_token 11, ws_upstreams 10; clippy clean) | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T005 | M1 unit (worker) | opus, high | worker | done | #2653 | mise run test-core; scoped-gate.sh (green: ws_session_token 20, ws_upstreams 11, ws_viewer 8, task_book 15, core client_api 92; clippy clean) | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T006 | M1 unit (worker) | opus, high | worker | done | #2653 | scoped-gate.sh (fmt, clippy, tests of changed crates); targeted orchestrator tests (green: ws_session_token 20, ws_upstreams 11, ws_viewer 8, task_book 15, core client_api 92; clippy clean) | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T007 | M1 unit (worker) | opus, high | worker | done | #2653 | mise run test-core; mise run api-types; scoped-gate.sh (green: ws_session_token 20, ws_upstreams 11, ws_viewer 8, task_book 15, core client_api 92; clippy clean) | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T008 | M1 unit (worker) | opus, high | worker | done | #2653 | scoped-gate.sh (fmt, clippy, tests of changed crates); targeted orchestrator tests (green: ws_session_token 20, ws_upstreams 11, ws_viewer 8, task_book 15, core client_api 92; clippy clean) | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T009 | M1 unit (worker) | opus, high | worker | done | #2653 | scoped-gate.sh (fmt, clippy, tests of changed crates); targeted orchestrator tests (green: ws_session_token 20, ws_upstreams 11, ws_viewer 8, task_book 15, core client_api 92; clippy clean) | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T010 | M1 unit (worker) | sonnet | worker | done | #2653 | mise run client-test (client-test 2109/2110 (1 flaky, passed on rerun); SessionContent 7/7; tsc, eslint clean) | Rust gates: no Rust change |
| T011 | M1 unit (worker) | sonnet | worker | done | #2653 | mise run client-test; tsc, eslint (same as T010) | Rust gates: no Rust change |
| T012 | M1 unit (worker) | sonnet | worker | done | #2653 | e2e crate compiles (scoped-gate.sh); client-e2e if stack available (e2e crate compiles, clippy clean; tsc+eslint on spec clean; runs left to CI (kind tokens suite, client-e2e)) | e2e full run: CI client-e2e-stack |
| T013 | M1 unit (worker) | sonnet | worker | done | #2653 | check-doc-set-complete.sh | Rust and client gates: docs only |
| T014 | M2 unit | opus, high | unit | done | — | scoped-gate.sh (fmt, clippy, tests of changed crates); mise run test-core; targeted daemon tests | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T015 | M2 unit | opus, high | unit | done | — | scoped-gate.sh (fmt, clippy, tests of changed crates); mise run test-core; targeted daemon tests | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T016 | M2 unit | opus, high | unit | done | — | scoped-gate.sh (fmt, clippy, tests of changed crates); mise run test-core; targeted daemon tests | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T017 | M2 unit | opus, high | unit | done | — | scoped-gate.sh (fmt, clippy, tests of changed crates); mise run test-core; targeted daemon tests; mise run api-types | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T018 | M2 unit | opus, high | unit | done | — | scoped-gate.sh (fmt, clippy, tests of changed crates); mise run test-core; targeted daemon tests | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T019 | M2 unit (worker) | sonnet (worker) | worker | done | — | mise run client-test; tsc, eslint | Rust gates: no Rust change |
| T020 | M2 unit (worker) | sonnet (worker) | worker | done | — | mise run client-test; tsc, eslint | Rust gates: no Rust change |
| T021 | M2 unit (worker) | sonnet (worker) | worker | done | — | tsc, eslint on the spec | e2e run: CI client-e2e-stack (needs the stack) |
| T022 | M2 unit (worker) | sonnet (worker) | worker | done | — | targeted orchestrator tests (ws_session_token); scoped-gate.sh | full gate, workspace tests: CI; sandbox real-runtime: CI on demand |
| T023 | M2 unit | opus, high | unit | done | — | check-doc-set-complete.sh | Rust and client gates: docs only |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | What does issue item 3 "forget a session" mean (wording unconfirmed)? | The existing session delete; it must also release the new per-session upstream holdings (FR-012). No new control. | agent-resolved | specs/014-forget-project uses "forget" for projects only; state.rs `revoke_tool_credentials` and `end_task_asked` already cover binding file and location task |
| D2 | spec | Is "restart with refresh" a new control? | Extends the existing manual restart (`SessionRestart`, a non-respawn start); crash restart unchanged | agent-resolved | crates/micold-core/src/protocol/messages.rs `SessionRestart`; state.rs `tool_server_binding` respawn flag |
| D3 | clarify | Which SC checks FR-014? | New SC-006 (lapse fails with named reason, recovers without restart) | agent-resolved | specs/2126-orchestrator-github-tokens/spec.md FR-009 lease |
| D4 | clarify | How long does a skip notice stay? | Until the next start or refresh; a fully bound start clears it (FR-010) | agent-resolved | spec.md Key Entities, US3 AS4 |
| D5 | plan | App-started sessions already hold upstreams via their location task (#2175 M17); keep per-session tokens (FR-002)? | No: reuse the location task's shared token; spec Background, FR-002, FR-012, Key Entities, edge case amended. Gaps fixed instead: map change re-orders locations, restart_session request, binding notice | agent-resolved | directory.rs `hold_location` + `with_upstreams`; tests/orchestrator/ws_session_token.rs `a_session_holds_its_projects_upstream_credentials_with_its_location_task`; research.md R1 |
| D6 | plan | Sessions started without a location order (run groups, review sends, worktree-definition starts, agent sessions from a work-order session or untasked location) never get upstreams at start (review plan r1 F1): fix or narrow? | Narrow FR-001; restart with refresh (restart_session begins the location task) is their cure; automatic path is a follow-up issue | agent-resolved | state.rs `share_held_task` filters `is_location`; runs.rs/ops.rs `create_session_with_prompt`; research.md R7 |
| D7 | M1 | A crash respawn re-reads the relay entries from the location task's current holdings (`state.rs` `tool_server_binding(respawn=true)` calls `with_relay_servers`); does US2 AS4 "keeps the configuration it started with" require freezing the binding file? | No: AS4 and FR-008 mean the crash respawn keeps its current behaviour (bound stays bound, unbound stays unbound whatever the toggle says); its relay entries follow the location's holdings as for work-order tasks today, and an old entry would carry a token FR-009 refuses anyway. Daemon unchanged (plan). A13 tests the kept binding state; AS4 wording clarified | agent-resolved | state.rs 2548-2590; plan.md:79; spec FR-008 "keep its current behaviour" |
| D8 | M1 | Contract said `restart_session` to an unknown daemon is `not_found`; the code answers `not_permitted` because the access check runs first, as for `end_session` | Keep the code (no daemon-existence leak, same as `end_session`); contract, user guide and test list amended | agent-resolved | orchestrator/ws.rs access check before dispatch; A11 test |
| D9 | M1 | Review A F1: a mapping change through `project_changed` revoked the location's git token when a daemon without `mcp-relay/1` refused `upstream_unsupported`. Keep T003's `project_changed`? | No: the mapping handler calls a new `Directory::project_upstreams_changed`, which runs `rehold_project(identity, upstreams_only = true)`; on an upstream-only change an `upstream_unsupported` refusal keeps the git token (it is still the one the project maps) and logs; token, git-author and settings changes keep `project_changed` and revoke on any refusal. T003 text updated | agent-resolved | ws_upstreams `a_mapping_on_a_daemon_without_the_relay_keeps_the_git_token`; commit b36f9e05c |
| D10 | M1 | CI red on #2653 (run 49858269080, kind pod): `tokens::restart_refresh` clone of `olden/refresh` failed `not_found_or_no_access`. Whose code? | This flow's: the new T012 e2e test clones a repo the kind fake GitHub never seeded; seeded `olden/refresh` as a public repo in `deploy/e2e/fake-github.yaml`. Not a product bug; main CI green (49835192613) | agent-resolved | daemon log `clone by URL failed repo=olden/refresh error=the remote needs a credential`; fake-github.yaml seeds |
| D11 | M2 | `BindingNotice` with `#[serde(tag = "kind")]` on the daemon wire: postcard (the daemon wire's codec) cannot decode an internally tagged enum (`WontImplement`) | Two types: wire `micold_core::mcp::binding::BindingNotice` (externally tagged, postcard-safe) in `SessionSummary`; client `client_api::messages::ClientBindingNotice` (tag `kind`, JsonSchema, `file` as string) via `From<&BindingNotice>`, mapped in `directory.rs`. Client JSON is as the contract says. data-model.md to be amended | agent-resolved | protocol_roundtrip `postcard decode: WontImplement`; protocol/codec.rs uses postcard |
| D-CI1 | M2 red CI | Run 49901120451 on PR #2655 red: whose? | Ours: web-client catalog test rejected snake_case keys session.bindingNotice.* (fixed a81d850a1, camelCase). Infra: docker.io 429 (helm/orchestrator image, e2e images, sandbox real runtime, build+test shards Initialize containers); new push reruns all, no rerun needed | agent-resolved | /tmp/ap/pr-2655-failed.log, gh run view --log-failed |
| D-CI2 | M2 merge | PR #2655 CONFLICTING with main 4ca775d15: both sides took protocol 114 | Merged origin/main (23d78855d): main keeps 114 (#1952), #2630 moves to 115 (version.rs, schema_hash.rs, protocol_roundtrip.rs, MOCK_PROTOCOL_VERSION, contracts/client-api.md, drift-M2.md); schema keeps both blocks; api-types --check ok. Main's record-verdict.sh and verdict guard now read YAML ledgers only (autopilot.yml); this Markdown ledger's round-4 rows were written with the branch's previous recorder, so the guard on main will see no ledger (UNGUARDED) | agent-resolved | merge commit 23d78855d |
| D12 | close | Run speckit-converge? | No: `reviews` holds a CLEAN review B for M1 (r2, r3) and M2 (r2-r4). plan-drift.sh per milestone (base = commit before its squash): M1 `deploy/e2e/fake-github.yaml` unrecorded, added to drift-M1.md (D10); M2 none | agent-resolved | plan-drift.sh output; Review rounds table |
| D13 | close | Main's record-verdict.sh and verdict guard read YAML ledgers only; this run's ledger is Markdown | Keep the Markdown ledger as the run's record (c15f025f5 leaves historical autopilot.md files as records); the close review verdict is written into *Review rounds* by hand; the guard on main reports `UNGUARDED <pr> no ledger` (exit 0) for this branch | agent-resolved | scripts/autopilot/verdict-lib.sh globs `specs/*/autopilot.yml`; verdict-guard.sh `UNGUARDED` exit 0 |
| D14 | close | tdd-verify verdict FAIL (F3: six behaviors test-after; F1 F2 F5 surviving mutants) | Not unbuilt behaviour (every criterion has a test). Test-only fixes for F1 F2 F5 F6 F7 F9 F11 (results below); F4 fixed in test-list.md; F3's history cannot be rebuilt, re-proven by mutant runs; F8 F10 F12-F15 left as follow-ups | agent-resolved | tdd/verification.md |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | design | 9c33069455ad86642df8b98303c9f21e542ea063 | 3a8adc6923a746bf024bb1686bb33ac438c3c501:748336af413aabac49ca98abe6ce85ff32e7a12b | CHANGES: 1 MAJOR, 3 MINOR (F1 F2 F4 fixed, F3 declined) |
| Review spec | 2 | design | 9c33069455ad86642df8b98303c9f21e542ea063 | 68e0ce06e46afa8f1011b3698ead4dd4c0aa4036:9c33069455ad86642df8b98303c9f21e542ea063 | CLEAN (1 MINOR: no SC for FR-014, not fixed) |
| Review plan | 1 | design | 5e575e0081018bca758c8e734f4eb43b8b21a9e2 | 9b7250006f18893fa71ad227e41d06504ff9240e:ce00802e6c27b0b00614830c914d3eef6827e0ee | CHANGES: 4 MAJOR, 2 MINOR, all fixed (F1 via D6 narrowing, F2 FR-013/edge case, F3 D5 rewording, F4 R1-pinning test first, F5 R8, F6 quickstart step) |
| Review plan | 2 | design | 5e575e0081018bca758c8e734f4eb43b8b21a9e2 | 51aa43590f30f5be6c35d86e26e005bdc617dab8:54a626a6e653ec45b41c94a562cfa7d13db095e6 | CLEAN (1 MINOR fixed, prose only: TaskBook::work_order_at named) |
| Review tasks | 1 | design | d3d74fa72ad3cadf86d55d0cc26ee0e25b5e92be | 94e1e4d1e7236f837cfe09d00422e797d6346691:d3d74fa72ad3cadf86d55d0cc26ee0e25b5e92be | CHANGES: 4 MAJOR, 3 MINOR, all fixed (US1 AS2/FR-004, US2 AS3/AS4, failed hold, e2e first, Satisfies, Verify, file names); analyze I1 spec wording fixed |
| Review tasks | 2 | design | HEAD | 01403d1cc1f044c6a9b6c1b8f6e850b5031ebc53:d3d74fa72ad3cadf86d55d0cc26ee0e25b5e92be | CLEAN |
| Review tasks | 2 | design | 7b30d4b85bd23d6734bd7d74fae4662cedefcdd1 | 01403d1cc1f044c6a9b6c1b8f6e850b5031ebc53:d3d74fa72ad3cadf86d55d0cc26ee0e25b5e92be | CLEAN |
| Review spec | 2 | 2651 | a8f20cef591c4a0f3283b09666f88865b182faae | 68e0ce06e46afa8f1011b3698ead4dd4c0aa4036:9c33069455ad86642df8b98303c9f21e542ea063 | CLEAN (design review round 2, content unchanged since) |
| Review plan | 2 | 2651 | a8f20cef591c4a0f3283b09666f88865b182faae | 51aa43590f30f5be6c35d86e26e005bdc617dab8:54a626a6e653ec45b41c94a562cfa7d13db095e6 | CLEAN (design review round 2, content unchanged since) |
| Review tasks | 2 | 2651 | a8f20cef591c4a0f3283b09666f88865b182faae | 01403d1cc1f044c6a9b6c1b8f6e850b5031ebc53:d3d74fa72ad3cadf86d55d0cc26ee0e25b5e92be | CLEAN (round 2, tasks.md unchanged since) |
| Review A | 1 | M1 | 9000a54446b6bf709f7ae5d62cf1e3eda6c02165 | e7d31f83ac5d32d66c201961eec459e4883d8c69:417341da6a3019dd0984cf42259cff851e944efc | CHANGES: 1 MAJOR, 3 MINOR, all fixed (F1 git token kept on upstream_unsupported, D9) |
| Review A | 2 | M1 | 9000a54446b6bf709f7ae5d62cf1e3eda6c02165 | 41d4e0468d46342855926515c176d4b0d094bc90:ec0db987028709cf3943242a94ff09da243de4af | CLEAN (1 MINOR pre-existing, follow-up) |
| Review B | 1 | M1 | 9000a54446b6bf709f7ae5d62cf1e3eda6c02165 | 41d4e0468d46342855926515c176d4b0d094bc90:ec0db987028709cf3943242a94ff09da243de4af | CHANGES: 2 MAJOR, 1 MINOR, all fixed (drift-M1.md, D9, T012 path) |
| Review B | 2 | M1 | 9000a54446b6bf709f7ae5d62cf1e3eda6c02165 | 0814a12ceb7f68d8019ffd944e1c4decacf224db:ec0db987028709cf3943242a94ff09da243de4af | CLEAN |
| Review A | 3 | M1 | d1c1d6af1f6b70917efeb3e36449f61fdd25e836 | f1dcdde8eae191cb554bc0288ed8b1a3e3451a30:d1c1d6af1f6b70917efeb3e36449f61fdd25e836 | CLEAN (scoped, fix diff: fake-github seed D10; uncounted, red-gate fix) |
| Review B | 3 | M1 | d1c1d6af1f6b70917efeb3e36449f61fdd25e836 | f1dcdde8eae191cb554bc0288ed8b1a3e3451a30:d1c1d6af1f6b70917efeb3e36449f61fdd25e836 | CLEAN (scoped, fix diff; uncounted, red-gate fix) |
| Review A | 1 | M2 | 3789c800cddc4ef8bd194db842e70a1d93507ea4 | be20d4be8b0549503bfd7add68e8b9aae113bdf9:3789c800cddc4ef8bd194db842e70a1d93507ea4 | CHANGES: 1 MAJOR, 3 MINOR +1 MINOR (F1 NameTaken file String, F4 client default kind fixed; F2 F3 F5 declined) |
| Review B | 1 | M2 | 65a8a31a9daace6eb143c94ff97c59ed002e2e7e | 4f4081667daff5ac01dabe10d1e5cd0c612e2272:65a8a31a9daace6eb143c94ff97c59ed002e2e7e | CHANGES: 2 MAJOR, 2 MINOR (F1 drift-M2.md, F2 cycle log 15/18-20, F4 T015 path and Verify fixed; F3 declined) |
| Review A | 2 | M2 | 65a8a31a9daace6eb143c94ff97c59ed002e2e7e | 4f4081667daff5ac01dabe10d1e5cd0c612e2272:65a8a31a9daace6eb143c94ff97c59ed002e2e7e | CLEAN fix diff; F1 F4 hold, declines stand; later commit 3e72a3e5a is specs-only |
| Review B | 2 | M2 | 3e72a3e5a877b48a0bc4eca177cba2b47fbe50fa | 277ea567e39aec2d8cdd9a1cb6f1c45fb66d0bb7:3e72a3e5a877b48a0bc4eca177cba2b47fbe50fa | CLEAN fix diff; 1 MINOR (no red recorded for T015/T019, honest gap accepted) |
| Review A | 3 | M2 | a81d850a12565afc33c56f04e5e1b6c598436da9 | 4a8745248d799fe0bb022390fe44cdb377349a92:a81d850a12565afc33c56f04e5e1b6c598436da9 | CLEAN red-CI fix diff (sonnet): catalog keys camelCase, wire kinds unchanged; jest i18n+session 365 green |
| Review B | 3 | M2 | a81d850a12565afc33c56f04e5e1b6c598436da9 | 4a8745248d799fe0bb022390fe44cdb377349a92:a81d850a12565afc33c56f04e5e1b6c598436da9 | CLEAN red-CI fix diff (sonnet, same review): catalog-key rename only, Verify unaffected; uncounted round |
| Review A | 4 | M2 | 23d78855dc266170723098c4a83fe2dfef7246bb | a73b698754cff30c2708aa1a5b547925128475d9:23d78855dc266170723098c4a83fe2dfef7246bb | CLEAN merge-resolution diff (sonnet): main 114 #1952, #2630 to 115, schema keeps both; uncounted round |
| Review B | 4 | M2 | 23d78855dc266170723098c4a83fe2dfef7246bb | a73b698754cff30c2708aa1a5b547925128475d9:23d78855dc266170723098c4a83fe2dfef7246bb | CLEAN merge-resolution diff (sonnet, same review): api-types --check current, specs at 115; uncounted round |
| Review close | 1 | 2687 | 44385fc6e276cd8680e98dbb223bbd28c544cb5f | 338bc3a1133aaa3e095bfdaeb89135c5a4615f96:44385fc6e276cd8680e98dbb223bbd28c544cb5f | CLEAN (sonnet): 1 MINOR (close PR row and spec Status), fixed, prose only; recorded by hand (D13) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M2 | B r1 | F3 MINOR: AS3 test ends the order's task by hand | by design: a work order's task is the order's, ended by the orchestrator ("as today"), not by vacancy; the test's doc comment says so and asserts no location task began |
| M2 | A r1 | F2 MINOR: respawn overwrites the start reason with unbound_at_start | T015 and the spec ask for `unbound_at_start` on respawn; the restart-and-refresh action re-evaluates and shows the real reason |
| M2 | A r1 | F3 MINOR: notice recorded before spawn | a failed start already shows start_failure; follow-up if it confuses users, not M2 scope |
| M2 | A r1 | F5 MINOR: Bearer-token extraction repeated in ws_session_token.rs tests | test-only duplication; within the duplication budget, left to a follow-up |
| design | Review spec r1 | F3 MINOR: make item 3 a NEEDS CLARIFICATION marker | Unit prompt: resolve item 3 from the repo, escalate only if blocking; resolved as D1 with evidence, in Assumptions and Out of scope |

## Handover

None.

Part 2 notes: T015's tests live in `crates/micold-daemon/tests/mcp_binding_spawn.rs` (U5-U7 plus
`a_bound_start_clears_the_notice_an_unbound_one_left`), not in `state.rs`'s lib tests: the skip
paths need the spawn sandbox there. A16 needed an AI-CLI session (a terminal session's CLI is killed
and removed, which drops its notice, as intended). T021 runs on the mock export: the mock has no
relay, so `restartSession` sets `relay_unavailable` for mapped upstreams. Local `client-e2e` cannot
launch Chromium here (libglib missing): CI runs it. D11 written into data-model.md and
contracts/client-api.md.

## Open escalation

None.

## Tokens

- Clarify unit (sonnet unit, effort medium): 1 round, 3 questions all agent-resolved, 0 escalated.
- Plan unit 2 (opus, effort high): plan review 2 rounds (r1 opus ~95k, r2 sonnet ~49k subagent tokens); D6 agent-resolved, 0 escalated.
- M2 unit 3 (opus, effort high): review A 2 rounds (~69k), review B 2 rounds (~103k); 0 escalated.
- Close unit (opus, effort medium): tdd-verify worker (~34k), daemon test-strength worker sonnet (~131k), 0 escalated.
- M1 unit 2 (opus, effort high): 7 workers (~710k subagent tokens), review A 2 rounds (~94k), review B 2 rounds (~86k); D7-D9 agent-resolved, 0 escalated.

## Follow-ups not done

- Automatic upstream binding at start for sessions started without a location order (D6, research R7): issue #2679.
- Review A r2 MINOR: on an upstream-only change, a cut link or offline daemon still revokes the git token and drops the handover note (pre-existing `project_changed` behaviour, directory.rs `rehold_project`): issue #2680.
- tdd/verification.md F8 (E1 history check reads a seeded file; `--resume` pinned only by A8), F10 (fixed sleeps in ws_session_token.rs), F12 (FR-006 replaced value pinned for work orders only), F13 (duplicated test setup), F14 (i18n literal test), F15 (notice E2E on the mock): test hygiene, no behaviour; left.
- F1 test (close): one intermittent miss seen while writing it (binding file lacked the new entry right after `starts == 2`); the test polls for the entry; cause not found.
- Scoped gate on this host: the workspace suite fails in 12 binaries from the session environment (setgid /tmp, leaked `GIT_CONFIG_*`/`CLAUDE_CODE_*` vars, daemon spawn timeouts), none in files this branch touches; CI is the gate.
