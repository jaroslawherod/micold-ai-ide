---
feature: 3074-hide-daemons
verdict: BLOCKED (test-first order cannot be graded: no test list and no cycle log); test strength measured, no gap found
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 505c23703
independent: partly # the close unit wrote none of the graded tests but the two cases of 505c23703
high_smells: 0
mutants_tried: 10
mutants_caught: 10
suite: "the scoped suites named below, green before each mutant; the whole suite is CI's"
---

# TDD verification: 3074

**Verdict: BLOCKED on the evidence of order, not on the tests.** The feature was planned with test tasks in `tasks.md`
(T001 "write failing tests", and so on) and without `tdd/test-list.md` and `tdd/cycle-log.md`, so no red run of the first
implementation is recorded. The rubric then gives no pass. Nobody can add that evidence afterwards.

Scope: a proportionate audit, run inline by the close unit: order in git, deliberate mutants on the rules that matter,
smells in the changed tests, and the criteria against the tests.

## Test-first evidence

| What | Class | Why |
|---|---|---|
| M1 and M2 as first built (`ff7a2e613` to `8484c5262`) | not gradable | tests and code are in the same commits; no red output is recorded |
| The fixes of the review rounds (`c2c2c9fa2`, `57b79e251`, `1cee025fd`, `68aa864f6`) | LIKELY | the ledger says that each has a test that failed before it; the output is not kept |
| Add project checks the user's daemon first (`505c23703`) | LIKELY | red seen: "Received instance is not checked", 1 failed and 10 passed; then green |

No existing test was skipped or loosened. The specs and tests of the removed section are deleted with it (T030, drift-M2.md).

## Deliberate mutants

One at a time, restored after each, the tree clean at the end.

| Mutant | Caught by |
|---|---|
| a daemon whose stop failed is started again (FR-009) | `fleet_upkeep::what_a_person_stopped_or_never_started_is_left_alone` |
| no first hour without forgetting (FR-018) | `fleet_upkeep::a_daemon_unseen_for_30_days_is_forgotten` and one more |
| a coordinator's daemon is forgotten (FR-019) | `fleet_upkeep::a_linked_or_a_coordinators_daemon_is_never_forgotten` |
| the pause between tries never grows (FR-012) | `fleet_upkeep::the_pauses_double_from_15_seconds_to_15_minutes_and_start_again_after_it_ran` |
| an emptied volume does not count as lost (FR-008) | `fleet_upkeep::a_daemon_that_can_never_link_again_does_not_count_and_is_not_started` and one more |
| forgetting takes nothing off the list (FR-016) | 7 tests of `upkeep`, first `a_daemon_unseen_for_30_days_is_forgotten` |
| a failed start removes the volume of a daemon that enrolled (FR-027) | `a_failed_start_by_itself_removes_only_a_daemon_that_never_enrolled` and two more |
| a worker's daemon counts as online for a person (FR-015) | `noDaemon.test.tsx`, 2 cases |
| a failure is shown while another daemon comes up (FR-015) | `noDaemon.test.tsx`, 1 case |
| the client waits where provisioning is off (FR-015) | `noDaemon.test.tsx` and `noDaemonPlaces.test.tsx`, 16 cases |

Commands: `cargo test -p micold-core --test main fleet_upkeep`, `cargo test -p micold-orchestrator --test orchestrator --
upkeep user_daemon`, `cargo test -p micold-orchestrator --test provisioning_supervisor`, `jest noDaemon SettingsPage`.

## Criteria

| Criterion | Test |
|---|---|
| FR-001 to FR-004, FR-026 | `apps/client/e2e/settings.spec.ts` (sections, the old address), `SettingsPage.test.tsx` |
| FR-005 | the client API tests, where no existing request case is changed (one vector is added and one mock follows a new signature): `provisioning_client_api.rs`, `client_enroll_api.rs`, `client_api_vectors.rs` |
| FR-006, SC-002 | `apps/client/tests/i18n/catalog.test.ts`; the search over docs in quickstart §A |
| FR-007 to FR-014, SC-005 | `fleet_upkeep.rs`, `orchestrator/upkeep.rs`, `provisioning_supervisor.rs` |
| FR-015 | `noDaemon.test.tsx`, `noDaemonPlaces.test.tsx`, `apps/client/e2e/no-daemon.spec.ts` |
| FR-016 to FR-022, SC-003, SC-004 | `fleet_upkeep.rs`, `orchestrator/upkeep.rs`, `daemons_registry.rs` |
| FR-027, SC-006 | `provisioning_supervisor.rs`, `provisioning_pod.rs`, `crd_provisioner.rs`, `user_daemon_e2e.rs` |
| FR-023, FR-024 | documents; the token example ran against a real orchestrator |
| FR-025, SC-001 | `orchestrator/user_daemon_e2e.rs` with a fake cluster; the real one is L16 of `scripts/e2e/e2e-kind-local.sh`, which runs in CI only |

## Gaps

1. No red run is recorded for the first implementation (above).
2. The rows on kind (L16, L26) had not run when this was written: a draft pull request does not start them.
