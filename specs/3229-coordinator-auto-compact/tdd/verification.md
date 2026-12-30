---
feature: 3229-coordinator-auto-compact
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: f721cc50e
behaviors: 9 # batches B1 to B9 of test-list.md
proven: 8
likely: 0
test_after: 0
no_test: 0
not_applicable: 1 # B9, characterization
high_smells: 1
criteria_total: 13 # acceptance scenarios
criteria_covered: 13 # US1.1 and US1.4 only in part
mutation_score: not measured # cargo-mutants not installed; 11 hand mutants in auto_compact.rs, 10 killed
suite: targeted only, 87 passed, 0 failed (14 + 19 + 38 + 2 + 14; the 4 v21 tests are within the first 14)
---

# TDD Verification: auto-compact threshold for coordinator sessions

**Verdict: FAIL.** An existing assertion was weakened (finding 1). It is a one-line fix, and no lost
protection was shown: the mutant that it cannot see is caught by other tests. The rest of the discipline holds.

## Test-first evidence

| Behavior | Class | Evidence |
| --- | --- | --- |
| B1 to B5 | PROVEN | red runs with output in cycle-log.md; `55c40ad30` changes tests and source together |
| B6 to B8 | PROVEN | red runs in cycle-log.md; `bc1cbf730` changes tests and source together. B8 records counts and two messages for five failures |
| B9 | NOT_APPLICABLE | characterization; the log records each guard broken once |

Order inside one commit cannot be seen in git; the red records are the log's own.
B3's terminal test was changed after its red, as the log says.
`tasks.md` and the test list agree; T018 is unticked.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | Weakened existing test, and re-implemented expectation. `Ok(AutoCompact::On { threshold_pct: Some(70) })` became `AutoCompact::parse(Some("on"), Some(70))`, the function that `setting()` calls, so a parse that drops the threshold makes both sides equal. A new test copies it. Should be the literal `Ok(On { threshold: Some(Threshold::Pct(70)) })`. T002 asked for this form. | `crates/micold-core/src/platform/daemon_config/tests.rs:715`, `:797` |
| 2 | MED | The unit test of `apply_unless_set` never has a compaction variable beside another variable, so `any` to `all` passes all core tests. Only the daemon test catches it. | `crates/micold-core/src/sessions/auto_compact.rs:323` |
| 3 | MED | A guard pins a known defect: after a crash respawn a worker has no compaction variable (`respawn.is_empty()`), although its setting says 70. The ledger lists this as a follow-up "To file". The fix for it must change this assertion. | `crates/micold-daemon/tests/mcp_binding_spawn.rs:1321` |
| 4 | MED | FR-010: a user's variable is tested from `[[ai.cli]].env` and `env_allowlist` only, not from the environment-include script or the confirmed project variables. | `mcp_binding_spawn.rs:1216` |
| 5 | LOW | In the structured view only the default window is tested; modes, the user's variable and other roles only in a terminal. | `respawn_backoff_ladder.rs`, `ws_coordinator_runtime.rs` |
| 6 | LOW | US1.3 "restart of the daemon": crash and resume are tested in one `DaemonState`, not across a new one. | `mcp_binding_spawn.rs:1168` |

## Mutation results

`cargo-mutants` is not installed and was not installed. Hand mutants, `auto_compact.rs` only, one at a time,
run against the core `auto_compact` tests (M5 also against `mcp_binding_spawn`). The file is identical to the
original afterwards, and the core tests are green again (14 passed).

| Mutant | Killed | Judgment |
| --- | --- | --- |
| M1 minimum window `>=` to `>` | yes | |
| M2 default window 180000 to 150000 | yes | |
| M3 missing mode means `default` | yes | |
| M4 `apply_unless_set` without guard | yes | |
| M5 `any` to `all` | by the daemon test only | finding 2 |
| M6 one name lost from `COMPACTION_VARS` | yes | |
| M7 no variable for a token window | yes | |
| M8 `parse` drops the percentage | yes | run alone, the positive assertion at `tests.rs:715` passes; the test fails only on its refusal loop |
| M9 mode not trimmed | no | older behaviour, no requirement names it |
| M10 threshold with `off` accepted | yes | |
| M11 `off` in the coordinator table becomes `default` | yes | |

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1.1 | B2, B3, B4 | yes; "compacts near 150K" itself is not tested (SC-001) |
| US1.2 | B3 (terminal) | yes |
| US1.3 | B3 | yes (finding 6) |
| US1.4 | B5 | prompt text only; no test that the instructions outlive a compaction (FR-013) |
| US2.1 to US2.3 | B6, B8 | yes; "manual compaction still works" rests on `DISABLE_COMPACT` not being set |
| US2.4 | B6, B7 | yes, through the configuration check |
| US2.5, US2.6 | B6, B8 | yes (finding 4) |
| US3.1 to US3.3 | B9 | yes |

SC-001 and SC-002 have no automated test: they need the real Claude Code, and T018 (quickstart B) was not run.
SC-004 is covered only as far as the variables a start gets.

## What was not audited

- No workspace suite, clippy or coverage; only the six targeted commands (all green). CI owns the rest.
- No `cargo-mutants` score. `state.rs`, `validate.rs`, `daemon_config/mod.rs` and the prompt were not mutated here.
- The real CLI's behaviour with the variables, performance, and the user guide text (FR-015).
- The running app and daemon were not touched.
- No remediation tasks were appended to `tasks.md` (the request allowed this file only).

## After the audit (close PR)

The verdict above is that of `f721cc50e`. What the close PR did with each finding:

| # | Done |
| --- | --- |
| 1 | Fixed: both assertions compare with the literal `Ok(On { threshold: Some(Pct(70)) })`, as text, because `platform` may not name a further type of a domain (plan decision D9) |
| 2 | Fixed: each compaction variable now stands beside another variable |
| 3 | Filed as #3251; its fix changes this assertion |
| 4 | Fixed for the environment-include script, by a test at a fresh start, a respawn and a resume. The confirmed project variables stay untested: they join the same assembled environment (`passed_env_for`) that the setting looks at |
| 5, 6 | Left: both views and every start use the same function, and the tests of the default prove that each view calls it |

SC-001 and T018: [quickstart.md](../quickstart.md), *Results of B*.
