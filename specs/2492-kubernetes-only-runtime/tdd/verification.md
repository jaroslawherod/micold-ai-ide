---
feature: 2492-kubernetes-only-runtime
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: ae9aae396
behaviors: 14 # 7 on the test list (M4, M7) + 7 the auditor derived for unlisted milestones
proven: 0
likely: 6
test_after: 4
no_test: 1
not_applicable: 3
high_smells: 1
criteria_total: 19 # FR-001..FR-019
criteria_covered: 10 # with an automated test; 8 have none by nature, FR-019 lost its test
mutation_score: not measured # 5 hand mutants: 4 caught, 1 survived
mutants_survived: 1
suite: full suite not run (targeted runs only, all green on unmutated source)
---

# TDD Verification: Kubernetes is the only runtime

**Verdict: FAIL.** M6 removed the guard that forced the runtime-variant lists to cover every variant, so the
FR-005 test now compares two hand-written constants with literals.

Also blocking under the rubric: four behaviors have no recorded red, and one kept behaviour (the pod's AI CLI
sign-in relink at session start) can be deleted with the daemon's tests still green. All milestones are
already merged, so these are follow-ups on `main`, not merge blockers.

The auditor did not write these tests. No subagent was available, so the smell pass ran in the auditing
context.

## Test-first evidence

History is squashed, one commit per milestone, so nothing can be `PROVEN`. The test list and cycle log cover
M4, M7 and parts of M6 and M9. Rows X1-X7 are not on the list.

| Behavior | Class | Evidence |
| --- | --- | --- |
| A1 daemon-spawning tests run on a kubernetes file | NOT_APPLICABLE | A test conversion checked by `--list` counts, no red possible. The list labels it `example` |
| U1 helper file is a valid kubernetes daemon | LIKELY | cycle 1 red; `2e6edd6d2` |
| U2 helper carries `data_dir`, `idle_stop` | LIKELY | cycle 2 red |
| U3 daemon starts on the helper's file | NOT_APPLICABLE | characterization; cycle 3 mutant |
| U4 K1 tests rewritten off removed runtimes | NOT_APPLICABLE | characterization; `removed-tests-m4.md` |
| U5 client API schema names no removed runtime | LIKELY | cycle 4 red; `35cf4f489` |
| U6 Runs scope note | LIKELY | cycle 5 red; not run here |
| X1 start refuses other or missing kinds (FR-003) | TEST_AFTER | cycle 7: "written after the source", proven by mutant |
| X2 start refuses a retired settings key (FR-018) | TEST_AFTER | cycle 7, same; only the `daemon.home` ordering has a red (X6) |
| X3 removed-runtime registry entries kept, one runtime (FR-008, FR-005) | TEST_AFTER | cycle 6: "red: not run" |
| X4 `config --migrate` (FR-018) | TEST_AFTER | no cycle entry for M2 (`bb42ac3be2`) |
| X5 `remote` subcommands gone (FR-004) | LIKELY | cycle 9 red |
| X6 retired key found under `daemon.home` | LIKELY | cycle 8 red |
| X7 pod session start relinks AI CLI sign-ins (K2, FR-014) | NO_TEST | finding 2 |

A recorded mutant shows that X1-X3 can fail. It does not show they came first.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | Weakened existing test and tautological assertion. M2's `the_lists_cover_every_variant_today` had an exhaustive `match` over `Kind`, so a new variant failed to compile until listed. `cf7db6380` removed it. `kubernetes_is_the_only_kind_and_runtime` now compares `Kind::ALL` (`[Kind; 1]`) and `DaemonRuntime::LABELS` (`[&str; 2]`) with literals. A new variant with its `as_str`/`label` arm but no list entry passes. Should assert: an exhaustive `match` that ties each variant to its list entry. The doc comment there still says the lists come from "one function each". | `crates/micold-core/tests/runtime_variants.rs:12-25`; `crates/micold-core/src/platform/daemon_config/mod.rs:145`; `crates/micold-core/src/fleet/daemons.rs:379`. From reading; no mutant compiled |
| 2 | HIGH | Deleting the call `self.relink_ai_cli_sign_ins_before_launch(id)` passes every daemon test run: `--lib` 523, `--test main` 109, `ai_cli_config` 4. A pod session would start without its sign-in. The linking function is unit-tested; its one production call is not. PR #3023 says CI's pod has no sign-in, so no e2e covers it either. Should assert: an AI CLI start links the delivered file, with the delivery root injectable (it is fixed under `/run/micold`). | `crates/micold-daemon/src/platform/state.rs:8719`; `crates/micold-core/src/sessions/ai_cli_sign_in.rs:41` |
| 3 | MED | FR-019 names a test ("no volume name appears in both pod specs, asserted by rendering"). It was added as T022 and deleted with `chart-daemon-pods.test.sh` by `fadcc0e604` (#2838), which also removed the chart's daemon pods. The requirement was never reworded. The `test-daemon` container still shares `/run/micold` inside the orchestrator pod. | `spec.md` FR-019; `deploy/helm/micold/templates/deployment.yaml:293-307` |
| 4 | MED | `editable()` is now `false` for the only kind, so the write paths behind it cannot run. Their tests (inline script write, rollback, mode and symlink, allowlist write) were removed as host behaviour, leaving unreachable, untested code. Delete it, or say why it stays. | `crates/micold-daemon/src/platform/startup_edit.rs:55,247`; `crates/micold-daemon/src/workspaces/env_allowlist_edit.rs:93` |
| 5 | LOW | Test list and cycle log are stale: `scripts/build-lock.sh` (now `scripts/dev/`), a `sandbox-real-runtime` acceptance command, `apps/client/tests/runs/` (now `tests/features/coordination/runs/`). The list covers M4 and M7 only. | `tdd/test-list.md:43,60,64` |

## Existing tests the feature changed

- Test functions removed per commit: M6 111, M8-M10 562, M11 5, M5b 1 (name-based count, renames
  included). Removal lists exist: `removed-tests-m4.md`, `removed-tests-m8.md`, PR #3013's table for M6.
- Sampled removals that looked like kept behaviour (start-script and allowlist web editing, AI CLI config
  seeding, the fingerprint-mismatch test) were host-only or rewritten with the same assertions. The web tests
  now assert `not_editable`, which matches what a pod already did.
- The only `#[ignore]` added (M2) was removed at M6.
- The one weakening found is finding 1.

## Mutation results

`cargo-mutants` was not run. Hand mutants, one at a time, each restored with `git checkout`; `git status`
afterwards showed only the pre-existing edit of `docs/user-guide/orchestrator-mode.md`.

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| `daemon_config/mod.rs`: `"host"` parses as Kubernetes | X1 | No | `config_load` real-binary refusal failed |
| `daemons.rs` `is_startable` returns `true` | X3 | No | `runtime_variants` registry test failed |
| `settings.rs` migration always rewrites the `.bak` | X4 | No | `keeps_an_existing_backup_when_a_retired_key_returns` failed |
| `startup_edit.rs` `editable` returns `true` | pod config is not editable | No | `a_pods_start_script_is_not_edited_here` failed |
| `state.rs:8719` relink call removed | X7 | Yes | Real behaviour change, finding 2 |

## Traceability

| Criterion | Tests | End to end |
| --- | --- | --- |
| FR-003, US2.1, US2.3 | `config_load` refusals, `daemon_config/tests.rs` | Yes, real binary |
| FR-004 | `the_real_binary_has_no_remote_subcommand` | Yes |
| FR-005, SC-001 | `runtime_variants` (finding 1) | No |
| FR-006, US2.2 | `scripts/tests/chart-defaults.test.sh` `oldmode` | Skipped here: no `helm` |
| FR-007 | `the_schema_names_no_removed_runtime`, `RunsView.test.tsx` | Schema only |
| FR-008, US5.1, SC-007 | `a_registry_of_removed_runtimes_loads_unsupported_and_is_saved_unchanged` | Through the settings store |
| FR-010, US3.1 | `ci_gate_covers_every_job`, `ci-plan`, `classify-change`, `ci-complete-verdict` suites | Workflow scan |
| FR-014, US2.4 | kind e2e jobs in CI | Not run here |
| FR-017 | `crates/micold-core/tests/project.rs` colon paths | No |
| FR-018, US5.2 | `config_migrate.rs`, `migrate_retired_tests`, `config_load` refusals | Yes, real binary |
| FR-019 | none (finding 3) | No |
| FR-001 | `check-removed-paths.sh` (its own suite; the run here found no reference) | n/a |
| FR-002, FR-009, FR-011, FR-012, FR-013, FR-015, FR-016 | none: moves, deletions, docs and process | n/a |

SC-002 (green per merge commit) was not verified. SC-003 to SC-005 are M13 (T056, T057, unticked). For
SC-005: `crates/*.rs` is 485,919 lines against the 414,865 baseline because other features merged meanwhile;
the ten feature commits net -26,809.

## Targeted runs at `ae9aae396`

All green: core `runtime_variants` 3, `client_api_` 15, `ci_gate_covers_every_job` 4, `release_` 13 (1
ignored), `project::` 7, `daemon_config::test_file` 3, `migrate_retired` 6; daemon `config_load` 21,
`config_migrate` 3, `daemon_stop` 2; orchestrator `ws_startup` 6, `ws_env_notice` 2; shell
`check-removed-paths`, `documentation-set`, `ci-plan` 287, `classify-change` 149, `ci-complete-verdict` 78.

## What was not audited

- The full workspace suite, clippy, coverage and timing.
- kind e2e, chart suites (no `helm`), client Jest (no `node_modules`), docs link check.
- The smell pass is partial: it covered `runtime_variants`, `test_file`, `config_migrate`, the new
  `config_load` tests, `pod_home`, the relink and migration unit tests, and the rewritten startup,
  allowlist and web-socket tests. Other new or converted tests (M2 proof tests, M4's ~25 converted files,
  `image_ref`, `clone_failure`, `setup`, `supervisor`, the client TypeScript tests) were not read.
- Removed tests were checked by name and sample, not all 679 bodies.
- PR #3002 and other non-feature commits that deleted `sandbox_real_*` or `ssh_real*` tests.
- Performance and load: no criterion, not assessed.
