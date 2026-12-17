---
feature: 2286-orchestrator-bots-m1-depth
verdict: FAIL
verified_at: 770869294
behaviors: 47 # A1-A17, U1-U30
test_after: 8 # A4, A12, A13, A14, A16, A17, U7, U27
no_test: 0
not_applicable: 1 # A11 (skill prose, review only)
high_smells: 0
criteria_total: 17
criteria_covered: 16 # US2-6 (A11) is review only
mutation_score: n/a # delegated to CI (see Mutation)
suite: core green except one host-only test; daemon mcp depth/parent/max_depth 62 passed at 770869294; after the close test edits mcp_depth_limit 19 passed, config_load 20 passed
---

# TDD verification: depth limit and roles on the worktree parent chain (spec 2286, M1 to M3)

**Verdict: FAIL** (this audit's finding). The close unit accepted the test-after findings as waivers (`test-list.md`, *Waivers*) and closed the spec with them; see *Remediation status*. The verdict is left as found. A12 to A17 (M3) are test-after: their tests landed in #2678, after the source landed in #2535, and cycle 8 records "red: none possible". The failure is a test-first evidence gap, not a test-quality one: no HIGH smell, no weakened test, and every acceptance scenario maps to a test.

## Suite (run at 770869294, not re-run by this audit)

- `mise run test-core`: all binaries green up to `tests/terminal_history_store.rs`, which fails one host-only test (`unix::the_directory_is_0700_and_the_file_0600`), the host-only red recorded at M1. The feature does not touch it.
- `scripts/build-lock.sh cargo test -p micold-daemon --test mcp -- mcp_depth_limit mcp_worktree_parent max_depth`: 62 passed, 0 failed (`/tmp/claude-65532/close-2286/qs.log`).
- Not run: the whole-workspace suite (CI is the gate) and `e2e-kind` (needs a cluster).

## Test-first evidence

- Commits batch tests and source, so history cannot show the order. Grades rest on `tdd/cycle-log.md`.
- Recorded reds exist for U1 to U6, U8 to U26 and U28 to U30, and for A1 to A3, A5 to A10 (cycles 1 to 7).
- TEST_AFTER: A4 and U27 (cycle 6 "already held", no red, no mutant); U7 (derive; a mutant stood in).
- TEST_AFTER: A12 to A17 (cycle 8). The only substitute is a manual mutant (`session.max_depth` added to `restart_keys`), which failed the live-edit test and was reverted. It covers the "applied live" half, not the V20 `last_error` half of A17.
- Committed `test-list.md` showed A12 to A17 PENDING while T022 to T025 and T030 were ticked. The working tree now has them DONE (test after, cycle 8).
- A11 (orchestrator-bot `SKILL.md` text) is DONE by review only; no runnable test.

## Existing tests

None weakened. Changes were fixture migrations to `place_worktree` (M1) and added `depth`, `role`, `max_depth` fields in two spec 1945 whole-object expectations (M2). Nothing removed or loosened across #2535, #2605, #2678.

## Findings

| # | Sev | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | MED (blocking: TEST_AFTER) | A12 to A17 have no recorded red; only a partial mutant substitute. | `tdd/cycle-log.md:106-108` |
| 2 | MED | A4, U27 and U7 never red (U7 mutant only). | `tdd/cycle-log.md:24-26` |
| 3 | MED | A11 verified by review only. | `orchestrator-bot` `SKILL.md` |
| 4 | LOW | A12 and A13 daemon test asserts only `is_ok()` for max_depth 1 and 4; the value is pinned in the core U22 test. | `crates/micold-daemon/tests/config_load.rs:242` |
| 5 | LOW | `Live::new` sleeps a fixed 300 ms for the watcher; live tests rely on a 5 s polling deadline. | `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs:531` |
| 6 | LOW | A16 test creates a session in `c`, while A16 says "create at depth 3". Check that `c` is depth 3 in that fixture. | `mcp_depth_limit.rs:558-566` |
| 7 | LOW | A15 "stay listed and untouched" is checked only by `start_session` still succeeding, not against `list`. | `mcp_depth_limit.rs:273-295` |
| 8 | LOW | A1 asserts `parent == "b"` but not depth 3. | `mcp_depth_limit.rs:181` |
| 9 | LOW | Relocation test duplicate in `store.rs`; eager tests in `worktree_parent.rs`. | `crates/micold-core/src/store.rs:2347` |
| 10 | LOW | U7, A4, U27 never red (see finding 2). | cycle log |

Smell catalogue: no assertion-free, tautological, re-implemented, over-mocked, or skipped test.

## Mutation

Not run here: `cargo-mutants` is not installed and the shared build lock is contended. Covered by CI's `mutants on the diff` jobs on PRs #2535, #2605 and #2678. M1 had one MISSED mutant (`tools.rs` `>` to `>=`), killed afterwards by `a_session_at_exactly_the_maximum_is_not_refused_for_depth` (ledger `autopilot.md`, *Follow-ups not done*). Plus the manual `restart_keys` mutation in cycle 8. The audit's first pass (the forked skill, before this file was rewritten) also ran 4 deliberate mutants, one at a time, each reverted with `git checkout -- <file>`: `worktree_parent.rs` `place` `>` to `>=` (caught by `place_admits_up_to_the_maximum_and_refuses_one_beyond`); `depth.rs` `Role::of` `>=` to `>` (caught by the U5 and U6 boundary tests); `worktree_parent.rs` `depth_of` unlinked `map_or(1, ..)` to `map_or(0, ..)` (caught by U12); `tools.rs` `create_session` `>` to `>=` (caught by `a_session_at_exactly_the_maximum_is_not_refused_for_depth`). No survivor.

## Traceability

All 17 acceptance scenarios map to tests; US2-6 (A11) has no automated test. A12 to A14 are covered by `config_load.rs`, `config_check.rs` and U22/U23. A15 to A17 are covered by `mcp_depth_limit.rs` and `config_reload.rs`.

## Remediation

- **R1** (MED, blocking): `tdd/cycle-log.md`. For each of A12 to A17, apply one deliberate mutant that fails its daemon-level test (A12/A13: ignore `max_depth` in config resolve; A14: skip V20 validation; A15: refuse start of existing sessions; A16: drop the live apply; A17: drop `last_error`). Record the failing output and the revert. Or record an explicit characterization waiver in `tdd/test-list.md`.
- **R2** (MED, blocking): `tdd/cycle-log.md`. Record a failing mutant for A4, U27 and U7 (A4/U27: swap the order of the depth and parent checks; U7: drop `rename_all`).
- **R3** (LOW): `crates/micold-daemon/tests/config_load.rs:242`. Assert the loaded `max_depth` equals 1 and 4, not only `is_ok()`.
- **R4** (LOW): `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs:531`. Replace the 300 ms sleep in `Live::new` with a wait on the watcher's status.
- **R5** (LOW): `mcp_depth_limit.rs:558`. Make the A16 test create at a depth 3 worktree and assert `c` is depth 3, or fix the A16 wording.
- **R6** (LOW): `mcp_depth_limit.rs:273`. After lowering the maximum, assert the worktree and session in `c` are still listed and unchanged.
- **R7** (LOW): `mcp_depth_limit.rs:181`. Assert depth 3 for `c` (`neighbourhood` from `IN_C`).
- **R8** (LOW): `tdd/test-list.md`. Record a waiver for A11 (review verdict and commit), or add a script test under `scripts/tests` that greps `SKILL.md` for the depth text.
- **R9** (LOW): `crates/micold-core/src/store.rs:2347` and `worktree_parent.rs`. Drop the duplicate relocation test and split the eager tests, when next touched.

### Remediation status (close unit, 2026-12-17)

- R3, R7 fixed (`config_load.rs` asserts the loaded value 3, 1, 4; the A1 test asserts `c` at depth 3, `worker`). Also fixed: `depth_and_role_add_no_entry_beyond_the_callers_scope` now asserts each entry's exact depth and role and builds its list without the `if`.
- R1, R2, R8 waived in `test-list.md`, *Waivers*.
- R4, R5, R6, R9 left as follow-ups (ledger, *Follow-ups not done*): test hygiene, no behavior gap.

## Not audited

Full suite, coverage, `e2e-kind`, accuracy of docs and skill prose, and whether the cycle-log reds are genuine.
