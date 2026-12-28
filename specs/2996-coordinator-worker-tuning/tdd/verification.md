---
feature: 2996-coordinator-worker-tuning
verdict: FAIL # test order only: some tests came with or after their code
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: f4a26938f
independent: partly # a fresh context that wrote none of the feature, but it also fixed findings 1 and 2
behaviors: not counted # the feature has no tdd/test-list.md
high_smells: 0 # in the files that were sampled
criteria_total: 30 # acceptance scenarios
criteria_untested: 0
mutants: 13 run, 11 caught, 2 survived # deliberate, sampled; no mutation tool in this image
suite: "orchestrator worker_tuning 90 passed, 1 ignored; CI of PR 3103 green with run-e2e"
---

# TDD verification: a coordinator diagnoses and tunes its workers

**Verdict: FAIL, for test order alone.** The cycle log itself says that a number of tests were written with or after their code,
and the rubric fails a feature for one of those. Nothing can repair that now. The behaviour is covered: every acceptance scenario
has a test, and the end-to-end tests of both deliveries passed on kind.

## Test-first evidence

No `test-list.md` was made, so the classes are by group of tasks. Each PR is one squashed commit on main, so the order in git cannot
back the log: the best class is `LIKELY`.

| Group | Class | Evidence |
|---|---|---|
| M1 to M4, M6 to M10, M12, M13 | LIKELY | a red run is logged, apart from the tests named below |
| T037, T038, T040, T041, T043 | TEST_AFTER | cycle 22: each was seen to fail on a fault made on purpose |
| T081 to T085, T087, T088 | TEST_AFTER | cycle 61: the same for most; it names those that were not broken |
| T057, T064, T073, T095 | TEST_AFTER | cycles 2, 7, 25, 26, 29, 36, 39, 42 and 75 |
| `workers::tuning` t1 to t6, `workers::additions` a1 | LIKELY | they need kind; first runs in CI. A1 was red once for a fault of the test (cycle 80) |

Existing tests: no assertion was removed or made weaker in the three merged diffs, and no test was skipped. Two exact comparisons
changed with the behaviour (`daemon_instance_crd.rs`: one rule more; `listener_reconcile.rs`: the worker's file has more fields).
One new test is ignored in a plain run on purpose, `a_user_confirms_and_reverts_in_the_browser`: `mise run client-e2e-real` runs it.

## Findings

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | HIGH | `a_declined_change_needs_something_new` passed when evidence of the same second as a decline lifted it (FR-012: after the decline) | assertion added; the mutant was not run again |
| 2 | HIGH | `only_a_kill_under_less_than_the_value_in_force_…` had no case of a kill under more memory than is in force now (FR-028) | assertion added; the mutant was not run again |
| 3 | MED | Several orchestrator tests sleep for a fixed number of looks to show that nothing happens (`worker_tuning_changes.rs:206`, `worker_tuning_e2e.rs:40`, `worker_tuning_evidence.rs:174`) | kept: an absence has no condition to wait for |
| 4 | MED | `a1` and `a_proposal_is_a_question_…` each prove several behaviours | kept: a second kind rig costs minutes |

## Deliberate mutants

Each was made alone and taken back; the tests of its area ran.

| Mutant | Rule | Caught |
|---|---|---|
| a decline's note is not masked | SC-007 | yes |
| a revert does not look whether the change is in force | FR-032 | yes |
| a revert loses the mark of an above-limit value | FR-032 | yes |
| three times the value in force is allowed | FR-018 | yes |
| the largest limit itself counts as above it | FR-018 | yes |
| a user's word counts in the second it was used | FR-014 | yes |
| evidence in the second of a decline lifts it | FR-012 | **no** (finding 1) |
| evidence under another value supports a raise | FR-013 | yes |
| a reason may hold a credential | SC-007 | yes |
| a lowered limit does not outdate a proposal | FR-016 | yes |
| an above-limit value stays under a lower limit | FR-019 | yes |
| the memory a worker was killed under is not looked at | FR-028 | **no** (finding 2) |
| a kill of this start is taken for an older one | FR-028 | yes |

## Traceability

`orch` is `crates/micold-orchestrator/tests/orchestrator`; *kind* is `crates/micold-e2e/tests/workers`.

| Requirement | Tests | Through the real entry point |
|---|---|---|
| FR-001 to FR-005, FR-040, SC-001 (US1) | `orch/worker_tuning_{diagnostics,evidence}`, `worker_pod_store` | kind t3 |
| FR-006 to FR-016, SC-003, SC-006, SC-010 (US3) | `proposal.rs`, `orch/worker_tuning_{proposals,write}`, `proposalBody.test.tsx` | `worker-tuning.spec.ts` in three browsers; kind t3, t4 |
| FR-017 to FR-019 | `worker_settings.rs`, `chart-listener.test.sh`, `a_value_above_the_limit_…` | kind t4 |
| FR-020 (US4) | `orch/worker_tuning_choice` | `a_change_is_taken_back_and_a_confirmed_model_binds` |
| FR-021, FR-022 (US5) | `worker_startup_script`, `session_env`, `orch/worker_tuning_script`, `credential_shape` | kind a1 |
| FR-023 to FR-025 (US6) | `additions` in core and daemon, `only_a_setting_of_the_workers_can_be_changed` | kind a1 |
| FR-026 to FR-030, FR-037 to FR-039, SC-002, SC-004, SC-005, SC-009 (US2) | `listener_reconcile`, `worker_resize`, `orch/worker_pods/{resize,settings}`, `orch/worker_tuning_resume` | kind t1 to t6 |
| FR-031 to FR-033, SC-008 | `orch/worker_tuning_{changes,write}`, `workerSettings.test.tsx` | kind t4; `worker-tuning.spec.ts` |
| FR-034 to FR-036, SC-007 | catalogue tests, `role_prompt_contract`, `orch/worker_tuning_secrecy` | kind t3, a1 |

FR-036 names the coordinator skill. #3021 has since removed that skill; the prompt of the coordinator
(`crates/micold-core/prompts/coordinator.md`) has the text, held by `role_prompt_contract`.

## What was not audited

- Mutants were a sample of 13 in five files of `micold-core` and `micold-orchestrator`. None was made in the daemon, the listener's
  reconcile rules, the client or the chart.
- The two mutants that survived were not run again after the assertions were added; both tests pass on the right code.
- Smells were looked for in a sample: the proposal, script, secrecy and `a1` tests, and a search for sleeps and skips in the others.
- No coverage run; no load or performance check. PostgreSQL ran in CI only.
- A daemon without the capability `worker-hold/1` has no test (D74).
