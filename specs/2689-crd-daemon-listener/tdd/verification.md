---
feature: 2689-crd-daemon-listener
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 92a5322 # HEAD; feature code identical to squash 6ca01e4 (later commits touch only tests/orchestrator/ws_units.rs among audited paths)
behaviors: 19 # no test-list.md: derived from the test-bearing code tasks of tasks.md (T001, T003-T009, T011-T013, T015-T017, T021-T024) plus one aggregate "review-fix tests" behavior
proven: 0
likely: 1
test_after: 17
no_test: 1
high_smells: 3
criteria_total: 20 # US1-US5 acceptance scenarios (3+3+5+3+3 = 17) are covered below; plus A1-A10 e2e steps counted as the end-to-end layer, not separately
criteria_covered: 17 # unit/integration level; end-to-end (kind) not run here
mutation_score: unmeasured # cargo-mutants not installed; 7 deliberate mutants run, 6 caught, 1 survived
mutants_survived: 1
suite: core lib daemon_instance 21 passed; core main daemon_instance_crd 9 passed; daemon listener_reconcile 19, crd_provisioner 10, listener_enrollment 4 passed; 0 failed; ~7 s test run after a 1m20s-1m40s build
---

# TDD Verification: Daemon instances from a template (CRD listener)

**Verdict: FAIL.** No red-phase evidence exists for 17 of 19 behaviors (no `tdd/test-list.md`, no `cycle-log.md`, ledger gates record only "green"), one behavior (`provisioner_for`, FR-015) has no test, and a deliberate mutant (enrol bound 120 s to 1200 s) survived the whole suite.

The audit was independent: I did not write these tests. All test and source files named below were re-read cold at HEAD.

## Test-first evidence

The feature was not planned through the TDD extension: `tdd/test-list.md` and `tdd/cycle-log.md` are absent. Behaviors are therefore derived from the code tasks in `tasks.md`. History is a single squash commit (`6ca01e4`, PR #2706, base `223e91f`), so ordering cannot be shown by git. The only red claim anywhere is the ledger gate of unit `M7-review-fixes` in `autopilot.yml:91-93`: "green (new tests red first)", with no command or output.

| Behavior (task) | Class | Evidence |
|---|---|---|
| T001 `ListenerNotRunning` cause | TEST_AFTER | ledger gate "green" only; `provisioning_supervisor.rs` test added in squash |
| T003 spec types, T004 names, T005 retry, T006 `settings_for` | TEST_AFTER | unit 1 gate: "green (36 tests)", no red |
| T007 CRD manifests and contract | TEST_AFTER | same; see F4 for what the test does not pin |
| T008 pure `reconcile::plan` | TEST_AFTER | same |
| T009 no token in reason text | TEST_AFTER | same |
| T011 lease, T012 executor, T021 delete/suspend/keep | TEST_AFTER | same |
| T013 listener enrol endpoint | TEST_AFTER | unit 2 gate lists only chart and shell checks; cargo gates "green" in unit 3 |
| T015 `FakeInstances`/`InstanceApi` | TEST_AFTER | no dedicated test; exercised only through T016 |
| T016 `CrdProvisioner`, T022 restart, T023 printer columns, T024 bounds | TEST_AFTER | green only |
| T017 `provisioner_for` backend switch (FR-015) | NO_TEST | `grep` finds no caller outside `orchestrator/mod.rs`; only chart/e2e shell checks reach it |
| Review-fix tests (listener_reconcile 10 to 17+, crd_provisioner extras) | LIKELY | ledger claims "new tests red first"; squash cannot corroborate; no output recorded |

### Existing tests changed by the diff

Checked `git diff 223e91f 6ca01e4` over existing test files (`enroll_http.rs`, `provisioning_minter.rs`, `provisioning_supervisor.rs`, `provisioned_store.rs`, `orchestrator/dispatch.rs`, `support/enroll_rig.rs`) and for removed assertions, `#[ignore]`, config exclusions, and threshold changes in `.github`, `mise.toml`, `scripts/guardrails-scope.conf`. Result: additions only. `enroll_rig.rs` generalizes `post` into `request` (call sites unchanged), `provisioning_minter.rs` widens `mod enroll_rig` to `pub(crate)`. No assertion removed or loosened, nothing skipped. No weakened existing test.

### tasks.md versus evidence

- `tasks.md:4` still says "Design only ... nothing below is built yet" while T001-T036 are all `[x]`. Stale header (LOW, F10).
- All ticked tasks have code and tests in the squash; none ticked without a test except T015, T017 (above).

## Findings

| # | Severity | Finding | Evidence |
|---|---|---|---|
| F1 | HIGH | No test-first evidence: no test list, no cycle log, squashed history, ledger records green only. 17 behaviors `TEST_AFTER` under the fail-closed rule. | `autopilot.yml:33-96`; absent `tdd/` |
| F2 | HIGH | Surviving mutant: the 120 s enrol bound is not pinned. `CrdBounds::default().enrol` 120 to 1200 passes all three daemon suites. The test only checks a lower bound on the paused clock, so any larger bound passes. Behavior FR-009 / US3.3 / SC-001 is `DONE`. | mutant at `crates/micold-daemon/src/orchestrator/provisioning/crd.rs:206`; test `crates/micold-daemon/tests/crd_provisioner.rs:177` (`>= 118`). Should assert the failure arrives at a time in [118, 122] s (or exactly the bound), and that at 100 s the start is still pending. |
| F3 | HIGH | Vacuous assertion: `assert!(w.has(Pod, "micold-daemon-d1") \|\| !w.cluster.calls().is_empty())`. The pod is named `micold-d1`, so the left side is always false and the right side is true whenever anything ran; the line proves nothing. | `crates/micold-daemon/tests/listener_reconcile.rs:331`. Should assert `w.has(ObjectKind::Pod, "micold-d1")` (and the next-pass shape on line 330). |
| F4 | HIGH | Tautological and unevaluated CRD rules: the test asserts the generated rule strings equal the constants `PARENT_RULE`, `IMMUTABLE_RULE` imported from the generator itself; the CEL is never evaluated. T007 claims "any other patch refused" and "forbidden fields rejected"; the test only substring-matches field names in the rule and uses serde (which ignores unknown fields) as the stand-in for API-server pruning. Only the kind e2e (A5, A6) can catch a wrong CEL rule, and it was not run. | `crates/micold-core/tests/daemon_instance_crd.rs:176` (tautology), `:190-197` (substring), `:133-147` (serde, MED framework-under-test). Should evaluate the CEL (e.g. with a CEL crate over old/new objects) or assert literal expected rule text written in the test. |
| F5 | HIGH | `NO_TEST`: the backend switch `provisioner_for` (FR-015, T017: `crd` or `pod`, one backend per deployment) has no test at any level in the Rust suites. | `crates/micold-daemon/src/orchestrator/mod.rs:712` |
| F6 | MED | `delete_while_the_listener_is_down_is_finished_when_it_resumes` does not model a down listener: delete then three passes is identical to a plain delete (US3.2 / FR-010 "listener was down"). A bug that only leaves orphans after downtime is not caught. Should seed the cluster and store with objects, mark the instance deleting without any pass in between, and construct a fresh `Executor` over the same store and cluster. | `listener_reconcile.rs:213-224` |
| F7 | MED | US4.1 "a fresh enrollment is used" on pod repair is not asserted: `a_deleted_pod_is_made_again...` checks pod and PVC counts but not that a new token was requested / enrol Secret recreated. | `listener_reconcile.rs:152-170` |
| F8 | MED | Real 1.1 s `sleep` to clear a rate limit (sleepy, wall-clock dependent). Inject a clock into `ListenerApi`. | `crates/micold-daemon/tests/listener_enrollment.rs:157` |
| F9 | MED | Eager and thin: `enrollment_by_standing_and_rate_limit` asserts four behaviors in one test with `(status, text.contains(..))` tuple asserts (assertion roulette); `a_missing_or_wrong_credential_is_401` has a vacuous `!text.contains(TOKEN)`. | `listener_enrollment.rs:83-105`, `:69` |
| F10 | LOW | `tasks.md:4` header says nothing is built; all tasks ticked. | `tasks.md:4` |
| F11 | LOW | Stale instructions and naming drift: the regen hint says `--test daemon_instance_crd` but the target is `--test main daemon_instance_crd::`; spec FR-009 names the cause `NotEnrolled`, code and tests use `FailureCause::LinkTimeout` (documented only in `crd.rs:9`). | `daemon_instance_crd.rs:21`, `crd_provisioner.rs:178`, `spec.md` FR-009 |
| F12 | LOW | `drop(rig.lease)` at the end of a test does nothing; assertion messages state values, not the rule (profile convention: messages explain the rule). | `crd_provisioner.rs:166`; `listener_reconcile.rs:169` |
| F13 | LOW | Single committed-snapshot test regenerates under an env var inside the test body (`MICOLD_UPDATE_CRD`): conditional write in a test, consistent with the repo's other homegrown snapshots (profile), so noted only. | `daemon_instance_crd.rs:30` |

Smell pass notes (no finding): `reconcile.rs` unit tests (`:206-478`) assert real transitions with specific values and boundary cases; the daemon tests use the profile's shared fakes (`FakeCluster`, `FakeMinter`) and add feature-specific doubles (`Tokens`, `FailingFor`, `BrokenStore`, `LosingLease`) that implement new traits, not duplicating a helper. The `kube_client_tls` test runs in its own `[[test]]` target, so its process-global assumption is isolated. Determinism and speed: the suites run in about 7 s total apart from F8.

## Mutation results

`cargo-mutants` is not installed, so no mutation score. Seven deliberate mutants, one at a time, each restored with `git checkout -- <file>` and the suites re-run green (core 21 + 9, daemon 10 + 4 + 19). Sample, not exhaustive: retention, capacity, retry/failed state, auth, lease, and the two orchestrator bounds.

| Mutant | Behavior | Survived | Judgment |
|---|---|---|---|
| `reconcile.rs:102` retention `Keep` to `Delete` | T021 US3.5 (data loss) | No | Caught by 3 unit tests |
| `reconcile.rs:174` `>=` to `>` | T008 US5.1 | No | Caught by `a_full_template_holds...` |
| `reconcile.rs:116` drop `Failed` guard | T008 FR-017 | No | Caught by `failed_stays_failed...` |
| `listener_api.rs:127` bearer check to `true` | T013 FR-006 (auth) | No | Caught by `a_missing_or_wrong_credential_is_401` |
| `lease.rs:40` `>=` to `>` | T011 FR-016 | No | Caught by `only_the_lease_holder_steps...` |
| `crd.rs:206` enrol 120 to 1200 s | T016 FR-009 | Yes | Real gap, F2 |
| `crd.rs:205` listener bound 30 to 300 s | T016 FR-019 | No | Caught only by `a_stale_lease...`; `no_status_within_30_s...` would pass (it also lacks an upper bound), so FR-019's 30 s is pinned by one test, incidentally |

Coverage: not run (`cargo-llvm-cov` absent; corroboration only).

## Traceability

Real entry point for every criterion is the kind e2e (`scripts/e2e-kind-listener.sh` A1-A10, CI `kube-e2e` shard `listener`), which was not run here (no kind). Rust-level tests below are the non-cluster layer.

| Criterion | Rust-level tests | End to end |
|---|---|---|
| US1.1 pod + status + online | `an_instance_gets_secrets_volume...`, `start_creates_one_instance...` (pod limits/image not asserted at executor level, only `settings_for` unit) | A3 (not run) |
| US1.2 orchestrator has no pod right | none (RBAC is chart/e2e) | A2 (not run); `chart-listener.test.sh` not audited |
| US1.3 listener down is reported | `no_status_within_30_s...`, `a_stale_lease...` (see F2 note on bounds) | A10 (not run) |
| US2.1 no extra pod | none in Rust | A4 (not run) |
| US2.2 worker `Unsupported` | `a_worker_is_left_alone`, `a_worker_is_unsupported...`, schema tests | A5 (not run) |
| US2.3 role limits | `settings_take_the_role_resources...` | A3 |
| US3.1 delete releases | `delete_while_the_listener_is_down...` (F6), `delete_releases_everything...` | A8 |
| US3.2 listener down at delete | weakly (F6) | A8 |
| US3.3 not enrolled in 120 s released | `the_enrol_clock_starts...` (F2) | A9 |
| US3.4 suspend/resume same PVC | `suspend_then_resume_reuses_the_volume`, `stop_suspends...` | A8 |
| US3.5 retention keep | `retention_keep_leaves_the_volume` | A8b |
| US4.1 pod repair, fresh enrol | `a_deleted_pod_is_made_again...` (fresh enrol not asserted, F7) | A7 |
| US4.2 orchestrator restart | `stop_suspends_and_a_restart_resumes...`, `a_failed_status_from_an_earlier_generation...` | A7 |
| US4.3 crash-loop cap | `a_failing_pod_is_retried_with_backoff_then_failed`, retry tests | none in e2e list |
| US5.1 maxInstances | `max_instances_holds_the_third`, `a_full_template...` | A6 |
| US5.2 forbidden fields | schema fixtures (F4) | A5 |
| US5.3 listener cannot read other namespaces | none in Rust | A2 |
| FR-015 one backend | none (F5) | chart checks |
| FR-012 no secret leaked | status/reason/log token tests | A8 leak check |

Untested criteria at Rust level: US1.2, US2.1, US5.3, FR-015 (cluster-only or chart-only by nature, except FR-015). Tests tracing to nothing: `listener_config_*` (config parsing, undocumented requirement, harmless) and `kube_client_tls` (traces to a bug found in e2e, no spec criterion).

## What was not audited

- The kind e2e itself (`scripts/e2e-kind-listener.sh`, A1-A10): no kind in this container; acceptance criteria rest on CI `kube-e2e` listener shard, which I did not read results for. Its status is unknown to this audit.
- `crates/micold-daemon/tests/kube_adapters.rs` (500 lines), `listener/store.rs` and `listener/token_client.rs` unit coverage, `fake_instances.rs`, `scripts/tests/*.test.sh`, and `chart-check.sh` were not smell-audited.
- Mutation was a 7-mutant sample, not a tool run; no coverage run; whole-workspace suite not run (only the named targets).
- Performance and load: no criterion, not assessed.
- Per-commit order: squashed; `LIKELY`/`PROVEN` cannot be established from git.
- `drift-M7.md` (untracked) was not read.
