# Cycle log: coordinator worker tuning (#2996)

Append only, newest last. Tests and code of a cycle are in one commit; what stands under *red* was seen before the code was written,
or is marked *checked afterwards*: the code was broken on purpose and the named test failed. That shows that the test can fail, not
that it came first.

## M1

### Cycle 1: effective value, limits, reference (T001, T003 to T005)

- red: `cargo test -p micold-core --lib daemon_instance` on stubs: `FAILED. 43 passed; 8 failed`: six of `worker_settings::tests`, the
  refusal of limits and the refusal of a reference on a coordinator
- green: `ok. 51 passed`
- passed at once: the default limits, the object's name, no project value, and the unchanged template hash (it is built from the settings of a role)

### Cycle 2: the CRDs (T002, T006)

- red: `cargo test -p micold-core --test main daemon_instance_crd`: `FAILED. 11 passed; 2 failed`: the committed files, and
  `worker_settings_keep_their_project_and_their_lists_have_unique_keys` (no rule and no list keys in the schema)
- green: `ok. 13 passed`

### Cycle 3: the chart (T007, T008)

- red: `scripts/tests/chart-listener.test.sh`: the listener's right on pods, both Roles on `workersettings`, the default limits, limits
  from the values, and a cluster of 1.29 failed
- green: `all 61 checks passed`

### Cycle 4: the reference and the project's end (T009, T010)

- red: `cargo test -p micold-orchestrator --test orchestrator worker_pods::settings` with the API and its fakes, without behaviour: `FAILED. 0 passed; 2 failed`
- checked afterwards, `--test crd_provisioner`: without the reference in `spec_of` and without the patch, both new tests failed (`left: None, right: Some("project-1")`)
- no red: the three request tests in `kube_adapters.rs`
- green: 20 of `crd_provisioner`, 78 of `worker_pods`

### T011

Compiles and is declared in `scripts/ci/ci-kind-checks.txt`. Unrun: no kind here.

### Cycle 5: findings of review A, round 1 (tests first)

- red: `scripts/tests/chart-listener.test.sh`: 9 of 71 failed: numbers from a values file came out as `1.073741824e+09`, and eight refused
  limits rendered. green: all 71
- red: `--test crd_provisioner a_lost_volume_is_still_told`: after the reference `Present` instead of `Emptied`. green: 21
- red: `--test orchestrator worker_pods::settings`: `a_project_that_goes_by_itself_takes_its_values_along`: nothing within 20 s at the
  first of its two removals. green: 3
- red: `--test main kube_instances_report`: `Ok(())` for a patch whose field the API server dropped. green
