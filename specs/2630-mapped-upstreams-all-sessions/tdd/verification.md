---
feature: 2630-mapped-upstreams-all-sessions
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against (no override or preset found)
verified_at: 96b627494 # HEAD; feature shipped as PR #2653 (M1, 5897acaf3) and #2655 (M2, 31ae9f4b7) on base a8abb9476
behaviors: 28
proven: 9
likely: 0
not_applicable: 13 # characterization pins of existing behavior, red by deliberate mutant
test_after: 6
no_test: 0
high_smells: 0
high_findings: 4 # F1 to F4 below
criteria_total: 21 # 15 FR + 6 SC
criteria_covered: 21 # every criterion has a test; F6, F7 are partial
mutation_score: unmeasured # cargo-mutants is not installed; 7 deliberate mutants sampled: 3 caught, 4 survived
mutants_survived: 4 # M1, M2, M4, M5; M1, M2, M4 are not equivalent
suite: scoped only: 74 passed, 0 failed (daemon orchestrator ws_session_token 22, ws_upstreams 12, mcp_binding_spawn 19, task_book 15, core binding/restart_session 6) and client SessionContent 16 passed; re-run after the mutants 19 + 34 passed; 12m05s wall, almost all waiting on the shared build lock
---

# TDD Verification: Mapped MCP upstreams in every session of a project (#2630)

**Verdict: FAIL.** Six behaviors (U5, U6, U7, C2, E1, E2) have no recorded red, and deliberate mutants
survive inside behaviors marked done: the restart's `allow_additional_session` flag (A8) and two of the
three places that drop a session's binding notice on delete (FR-012). Beside that, the M2 rows of
`test-list.md` still read RED or PENDING while `tasks.md` has every task ticked.

Independence: this audit was done from cold context by a session that did not write the tests. No
subagent was used for the smell pass; every cited line was opened and read by the auditor.

## Test-first evidence

History is not squashed on the feature branch (the PR merges to `main` were squash merges, the
branch commits above them were read). Test and source usually land in one commit, so history alone
proves "same commit", not "test first"; the cycle log's red decides.

| Behavior | Class | Evidence |
|---|---|---|
| A1 | NOT_APPLICABLE | Cycle 1: passes first run (R1), red by mutant `with_relay_servers ... \|\| true`. `1d3e4a3a2` is a test-only commit |
| A2, A3 | PROVEN | Cycle 2: real reds (`nothing within 20s`, `left: 200 right: 403`); `820d98b12` adds tests and `upstreams.rs`/`ws.rs` together |
| A4, A5 | NOT_APPLICABLE | Cycle 3: regression guards, red by mutant (`3688327b2`, test-only) |
| A6 | NOT_APPLICABLE | Cycle 4: R6 holds, red by mutant in `mcp_relay.rs` |
| U1 | PROVEN | Cycle 5: `unknown variant restart_session` red; `e12eece7e` test and source together |
| U2 | PROVEN | Cycle 6: stub-returns-`None` red; `d228b4ffc` test and source together |
| C1 | PROVEN | Cycle "C1" (unnumbered): `Unable to find an element with text` red; `5b2edc6f5` |
| A7 | PROVEN | Cycle 7: `reason: unsupported` red before T009; `fb385b2cb` |
| A8, A9 | NOT_APPLICABLE | Cycle 8: green first run, red by mutants (`SessionStop` removed, `SessionRestart` swapped) |
| A10, A11, A14 | NOT_APPLICABLE | Cycles 9 and 10: green first run, red by mutants |
| A12, A13 | NOT_APPLICABLE | Cycle 11: green first run (ledger D7), red by mutants in `tool_server_binding` |
| A15 | NOT_APPLICABLE | Cycle 12: an absence (FR-013), "no mutant", pinned as characterization |
| E1 | TEST_AFTER | Cycle 13 says it: "test-after ... red not observable here". T012 says "written before T007"; `417341da6` lands after `fb385b2cb` (T009) and `5b2edc6f5` (T011). Never run here (kind, Playwright) |
| A16 | PROVEN | Cycle 15: `left: Null right: Object {"kind":"relay_unavailable"...}` red; test and `state.rs` change in the M2 commits |
| U3 | PROVEN | Cycle 16: stub-to-`Disabled` red; `c403b4ecb` |
| U4 | PROVEN | Cycle 17: `postcard decode: WontImplement` red; `c403b4ecb` |
| U5, U6, U7 | TEST_AFTER | Cycle 18: "the red output was not recorded". `4dc67db08` changes `state.rs` and `mcp_binding_spawn.rs` in one commit, so history cannot show order |
| C2 | TEST_AFTER | Cycle 19: "the red output was not recorded". `252031cd9` has `SessionContent.tsx` and its test together |
| A17 | NOT_APPLICABLE | Cycle 20: "no red ... pin the existing delete path (R5)". Only one of its tests reaches the full delete path, see F2 and F7 |
| E2 | TEST_AFTER | No cycle log entry. The second test in `session-restart-refresh.spec.ts` (`252031cd9`) was added with the M2 client change. T021 says "written before T016" |

Existing tests changed by the feature (diffed on both PRs): no assertion removed or loosened, no test
skipped, renamed or filtered out, no threshold or scope config touched. Changes seen and cleared:
the `quit` helper extracted from `a_session_restarted_with_the_toggle_off_loses_its_earlier_credential`
(`mcp_binding_spawn.rs:754`, same steps); the pinned protocol version 114 to 115 in
`protocol_roundtrip.rs:1570` and `schema_hash.rs:379` (a real bump, in step with `version.rs`);
`classify.rs:285` sample arm widened to `restart_session`; helpers in `ws_session_token.rs` made `pub(crate)`.

`tasks.md` against the list: T015, T018, T019, T020, T021, T022 are `[X]` while their behaviors
(A16, U5, U6, U7, C2, E2, A17) read RED or PENDING on `test-list.md`; see F4. No behavioral task is
unticked with its behavior DONE.

## Findings

| # | Severity | Tag | Where | Finding |
|---|---|---|---|---|
| F1 | HIGH | test-strength | `crates/micold-daemon/src/orchestrator/directory.rs:1720` (A8, A9) | Mutant `allow_additional_session: true` to `false` in the restart's `SessionRestart` survived all 74 scoped tests. Every restart test has one session in its folder, so nothing pins that a restart works when the location holds another session. Add a two-session restart test. |
| F2 | HIGH | test-strength | `crates/micold-daemon/src/state.rs:9675` (`remove_session`), `:9882` (`supervise_exited_sessions_at`); test `mcp_binding_spawn.rs:850-893` (U7) | Mutants removing `binding_notices.remove` at each of these two sites survived; only the `remove_live_by_ids` site (`:8100`) is caught (mutant M3 failed `a_bound_start_clears_...:891`). FR-012 says delete removes the skip notice, and the server delete route (`server.rs:2160`) and the exited-session sweep are not pinned. T015 and T022 claim "removed on delete". |
| F3 | HIGH | test-strength | cycle-log Cycles 13, 18, 19; behaviors E1, E2, U5, U6, U7, C2 | `TEST_AFTER`: no red recorded for six behaviors (rubric: FAIL). Cycle 13 admits test-after; cycles 18 and 19 say the red was not recorded; E2 has no entry. Evidence cannot be rebuilt now; the next feature should record the red, and these six should be re-proven by a mutant per behavior (F1, F2 show this is where the survivors are). |
| F4 | HIGH | docs | `specs/2630-mapped-upstreams-all-sessions/tdd/test-list.md:44-58`; `tasks.md` T015-T022 | M2 rows A16 `RED`, U5-U7 `PENDING`, A17 `PENDING`, C2 `PENDING`, E2 `PENDING` while the tasks are `[X]` and the cycle log records green for all but E2. Frontmatter still `updated_at: 10e109d6e`, `suite_baseline: unknown`. A ticked task with a non-DONE behavior is a completion claim with no evidence on the list. Update the states to the observed ones (E1 and E2 `DONE (runs in CI)` only after CI run is checked). |
| F5 | MED | test-strength | `directory.rs:1700` (A8) | Mutant `Hold::Change` to always `Hold::Begin` survived. Cycle 8's own note says skipping the hold on a booked location also keeps A8 green, because the mapping change re-orders booked locations. The restart's re-hold of a booked location is unpinned. Test a restart after a change the re-order cannot have reached (daemon link cut at mapping time). |
| F6 | MED | test-strength | `crates/micold-daemon/tests/mcp_binding_spawn.rs:324` (`a_pi_session_spawns_...`) | U5 lists the `unsupported` notice. The Pi test asserts the log line only; no test asserts `BindingNotice::Unsupported` on a session (only `From<&SkipReason>` in core, `binding.rs`). US3 AS2 names the other reasons; this one rides the same code path but is unpinned. |
| F7 | MED | test-strength | `crates/micold-daemon/tests/orchestrator/ws_session_token.rs:1274` | `deleting_the_last_session_of_a_work_orders_folder_removes_its_binding_and_the_task_ends` calls `d.state.end_task_asked(&order)` itself, then asserts the token is refused. The name and US4 AS3 say the delete ends the task; the test ends it by hand, so it proves only the file removal (`:1272`) and that no location task began (`:1273`). Assert the task state after the delete without the manual call, or rename and trace to what it shows. |
| F8 | MED | test-strength | `crates/micold-e2e/tests/tokens/restart_refresh.rs:117-122` (E1) | The "history kept" check reads a conversation file the test seeded itself and looks for `"hello"`; a restart that dropped `--resume` and started a new conversation would keep that file and pass. `--resume` is pinned only by A8 (`ws_session_token.rs:822-826`). Never run in this audit (kind). |
| F9 | MED | test-strength | `ws_session_token.rs:887`, `:1207`, `:1276` | The refusals are `assert_ne!(status, 200, ...)`. Any 5xx or upstream 401 satisfies them. `ws_upstreams.rs:537` pins 403 for the same refusal; these three should pin the same code. |
| F10 | MED | test-strength | `ws_session_token.rs:666` (400 ms sleep for a 200 ms lease), `:1025` (300 ms negative wait) | Fixed sleeps. The lease test is sound only because the lease is a wall-clock value with no seam (cycle 4); the `:1025` wait proves absence for 300 ms only. Condition-based waits or a lease seam would remove both. |
| F11 | LOW | test-strength | `ws_session_token.rs` A1, A7, A12 (`binding_of` asserts the `mcpServers` entry) | The "allowed tools include `mcp__micold-<name>`" half of US1 AS1 and US2 AS1 is not asserted at the daemon level; only core's `plan_relay` unit (`binding.rs:351`) checks the argument. |
| F12 | LOW | test-strength | `ws_upstreams.rs:302` (pre-existing) | FR-006 "a replaced value is used on the next call" is pinned for work-order tasks only; the new location-task tests cover unmap (A3) and add (A2), not a replaced value. |
| F13 | LOW | docs | `ws_session_token.rs:650-657`, `:931-938`, `:1231-1238`, `ws_upstreams.rs:578-585` | Duplicated setup: the same `UpstreamGrant` literal four times, the binding-token extraction (`entry["headers"]["Authorization"]...trim_start_matches`) five times, the `create_session` plus `start_session` sequence three times. Extract one helper each (the file already holds `binding_of`, `relay_get`). |
| F14 | LOW | docs | `apps/client/tests/session/SessionContent.test.tsx` "has the restart string in English and Polish" | Asserts the JSON literals the source holds; fails only on a copy edit. The rendering tests above it already pin the English text. |
| F15 | LOW | docs | `apps/client/e2e/session-restart-refresh.spec.ts` second test; `packages/protocol/src/mock/index.ts` | The notice E2E runs on the mock, whose `restartSession` hard-codes `relay_unavailable`. It checks layout and "no value", not the daemon. The daemon half is A16 and the client half C2, so the chain holds, but the test list calls it "E2E: relay-unavailable notice visible". |

No `unbuilt behaviour` findings: every spec requirement has code and at least a partial test (F6, F7, F12
are gaps in tests, not in the build). No smell from the HIGH list (assertion free, tautological,
re-implemented, doubled subject, over-mocked, vacuous, self-approving snapshot, conditional logic in the
test, skipped) was found in the changed tests. The `client_session_until` loop
(`ws_upstreams.rs:658`) is a wait helper, not a branch over what is asserted.

Properties: the daemon tests run on the real in-process orchestrator and a real tool server and relay,
with a loopback fake upstream; they are deterministic apart from F10, and 74 tests took under 15 s of
test time once built. Specific failure messages throughout (every assertion carries the rule). Foreign
style or bypassed utility: none beyond F13; the tests use `Api`, `daemon`, `stand` from the existing
orchestrator support modules and the `mcp_support` helpers.

## Mutation results

Tool: none (`cargo mutants` is not installed; the profile's `mise run mutants-diff` needs it). Method:
deliberate mutants, one at a time, scoped to files the feature changed, each restored with
`git checkout` and the tree confirmed clean, then the scoped suite re-run green (19 + 34 passed).
Rust mutants ran `--test mcp_binding_spawn` and `--test orchestrator -- ws_session_token:: ws_upstreams::`;
TS mutants ran `SessionContent.test.tsx`. Sample: 7 mutants on 5 behaviors; not exhaustive.

| Mutant | Behavior | Survived | Judgment |
|---|---|---|---|
| M1 `state.rs:9675` drop `binding_notices.remove` in `remove_session` | U7, A17 (FR-012) | Yes | Not equivalent: a deleted session keeps a notice entry and `binding_notice(id)` still returns it. F2 |
| M2 `state.rs:9882` same, in `supervise_exited_sessions_at` | U7, A17 (FR-012) | Yes | Not equivalent, as M1. F2 |
| M3 `state.rs:8100` same, in `remove_live_by_ids` | U7 | No | Caught by `a_bound_start_clears_the_notice_an_unbound_one_left` (`mcp_binding_spawn.rs:891`) |
| M4 `directory.rs:1720` `allow_additional_session` true to false | A8 | Yes | Not equivalent: a restart beside another session would be refused. F1 |
| M5 `directory.rs:1700` hold always `Hold::Begin` | A8 | Yes | Probably masked by the mapping-change re-order (cycle 8 note); F5 |
| C-M1 `SessionContent.tsx:98` restart sends `daemon` as the session | C1 | No | Caught by `restarts the session from its menu...` |
| C-M2 `SessionContent.tsx:242` `unbound_at_start` shows the `disabled` text | C2 | No | Caught by `renders {"kind":"unbound_at_start"}` |

Score: 3 caught of 7 sampled in the Rust-and-TS sample is not a mutation score and must not be compared
to one; it says the delete and restart paths have gaps. The `cycle-log` mutants (A1 to A15, U2) were
taken from the log, not re-run, except as listed above.

## Traceability

Real entry point = the client API over the websocket to the in-process orchestrator with a linked
daemon (`Api::client`, `ws.ask`), or the daemon's `start_session`/`delete_session` for daemon-side
behavior.

| Criterion | Tests | End to end |
|---|---|---|
| FR-001, SC-001 | A1, A7, A12, E1 | Yes (client API, binding file) |
| FR-002, SC-003 | A1, A15, A16, U3 | Yes (value searched for in file, audit rows, row) |
| FR-003 | A1, A4 | Yes; "skip an upstream with no saved value" is pre-existing, not re-tested here |
| FR-004 | A1 | Yes (audit `upstream.handed`) |
| FR-005 | A5, A10, U2 | Yes. A5 starts the order's session daemon-side; a client create there is refused today (cycle 3) |
| FR-006 | A2, A3 | Yes for add and unmap; replaced value only for work orders (F12) |
| FR-007 | A7, A8, A14, C1, E1 | Yes |
| FR-008 | A12, A13 | Yes |
| FR-009 | A3, A9 | Yes (F9: status pinned loosely in A9) |
| FR-010 | A16, U3, U4, U5, U6, U7, C2 | Yes for relay, name taken, server unavailable, write failed, disabled, unbound at start; `unsupported` not asserted (F6) |
| FR-011, SC-004 | U3, A16, C2, E2 | Yes (names only) |
| FR-012, SC-005 | A17 (two tests), U7 | Partly: two sessions and the last-session token refusal are pinned; two notice-drop paths survive (F2); work-order task end is hand-called (F7) |
| FR-013 | A15 | Yes |
| FR-014, SC-006 | A6 | Yes (fixed sleeps, F10) |
| FR-015 | none (documentation) | `docs/user-guide/orchestrator-mode.md:472-512` read: restart, kinds table present |
| SC-002 | A8, E1 | A8 yes; E1 not run (F8) |

Acceptance scenarios: US1 AS1-4 (A1, A4, A5), US2 AS1-4 (A8, A9, A12, A13), US3 AS1-4 (A16, U5, U6, U7),
US4 AS1-3 (A17). Every scenario has a test; US3 AS2 (`unsupported` variant) and US4 AS3 are partial.

Untested criteria: none. Tests tracing to nothing: none found; the mock restart test in
`packages/protocol/tests/mockProjects.test.ts` and the `restartSession` stub in `api.test.ts` serve the
client E2E and type contract.

## What was not audited

- Mutation was not measured by a tool (not installed; nothing installed during the audit). The sample is
  7 mutants; the other behaviors, and `rehold_project`, `UpstreamService::map` and the `ws.rs` handler,
  were taken from the cycle log's mutants, not re-run.
- Not run: the full workspace suite, `mise run gate`, `mise run test`, client E2E (Playwright, needs pnpm
  browsers), the kind suite (`restart_refresh.rs`), the sandbox real-runtime suite, `mise run client-test` in full.
  E1 and E2 were read, not executed; their CI result was not checked.
- Coverage (`mise run coverage-diff`) was not run (cargo-llvm-cov not installed).
- `packages/protocol` mock, generated schema and TS types were read in the diff only, not mutated.
- Test-first ordering inside a single commit cannot be shown by history; it rests on the cycle log.
- The `docs/user-guide` text was checked for presence of the restart and kinds table, not for accuracy.
- Performance and load behavior: no criterion, no test, not assessed.
- Unrelated changes on the branch (merges of `main`, #1742, #1952, #1957, #2286, #2657) were excluded.

No remediation section was appended to `tasks.md` (the audit instruction said not to edit any other file).
First fixes, in order: F1 and F2 (a test each, run `scripts/build-lock.sh cargo test -p micold-daemon
--test orchestrator ws_session_token::` and `--test mcp_binding_spawn`, then repeat M1, M2, M4), then F4 (list
states), then record reds for the F3 behaviors with a mutant each.

## Remediation at close

Test-only changes in the close PR (no production code changed):

| Finding | Result |
|---|---|
| F1 | `restart_session_succeeds_when_the_folder_holds_another_session` (`ws_session_token.rs`); mutant M4 now caught |
| F2 | `removing_a_session_drops_its_binding_notice`, `a_session_the_exit_sweep_drops_leaves_no_binding_notice` (`mcp_binding_spawn.rs`); mutants M1 and M2 now caught |
| F3 | History cannot be rebuilt; the surviving-mutant behaviors are re-proven by F1, F2, F5 mutant runs |
| F4 | `test-list.md` states and frontmatter updated |
| F5 | `restart_session_reholds_a_booked_location_after_an_unmapping_the_link_missed` (`ws_session_token.rs`); mutant M5 now caught |
| F6 | The Pi spawn test asserts `BindingNotice::Unsupported` on the session |
| F7 | Renamed to `deleting_the_last_session_of_a_work_orders_folder_removes_its_binding_and_leaves_the_orders_task`: a work order's task is the orchestrator's and outlives the delete (asserted, 200); refused (403) only after the order's task ends |
| F9 | The three refusals pin 403 |
| F11 | A7, A8, A12 assert the CLI got `mcp__micold-metrics`; A1 is a terminal session with no CLI argv, left |
| F8, F10, F12-F15 | Left as follow-ups (ledger *Follow-ups not done*) |
