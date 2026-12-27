# Plan drift, M1

One row for each file that `scripts/autopilot/plan-drift.sh` does not match to a path in tasks.md. `planned`: tasks.md names it by
a short path (`core/`, `orch/`, `{a,b}`).

| Path | Task | Reason |
|---|---|---|
| `crates/micold-core/src/fleet/daemon_instance/{crd,spec,worker_settings}.rs` | T001, T003 to T005 | planned |
| `crates/micold-orchestrator/src/fleet/provisioning/{crd,worker_settings}.rs` | T010 | planned |
| `crates/micold-orchestrator/src/fleet/provisioning/service.rs`, `src/platform/runtime.rs` | T010 | wiring: the cluster's API for the kind, and who names a worker's project |
| `crates/micold-orchestrator/src/coordination/worker_pods.rs` | T010 | the patch at boot and the deletion run in the driver of the workers' pods, which has the cluster and the rows |
| `crates/micold-orchestrator/src/coordination/worker_pods_store.rs` | T010 | the row of a worker's pod says which project its daemon works on |
| `crates/micold-orchestrator/tests/{kube_adapters,listener_reconcile}.rs`, `tests/orchestrator/{coordinator_pods,worker_pods}.rs` | T009 | requests of the new API; the new field in fixtures |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods/settings.rs` | T009 | the boot patch and the deletion over a running orchestrator |
| `deploy/helm/micold/crds/{daemoninstances,daemontemplates}.yaml` | T006 | planned |
| `deploy/helm/micold/templates/{daemontemplate,listener-rbac,provisioner-crd-rbac}.yaml` | T008 | planned |
| `docs/user-guide/daemon-templates.md` | T008 | two rows of its value table; the text is T071 |
| `scripts/ci/ci-kind-checks.txt`, `scripts/ci/ci-kube-shards.json`, `scripts/e2e/e2e-kind-workers.sh` | T011 | the declaration that every kind test needs |
| `scripts/tests/chart-listener.test.sh` | T007 | the rights of both Roles are asserted here, not in `chart-defaults` or `chart-check`; so those two did not change |
| `crates/micold-core/src/fleet/daemon_instance/reconcile.rs` | T004 | its test fixture gets the new field; no behaviour |
| `crates/micold-core/src/fleet/daemon_instance/workload.rs` | T005 | one test: a changed limit leaves the template hash as it is, asserted where the hash is made |
| `crates/micold-e2e/tests/workers/main.rs` | T011 | the module line of `tuning.rs` |
| `crates/micold-orchestrator/src/workspaces/projects_store.rs` | T010 | review A3: a project also goes by itself; its store tells which rows went |
| `deploy/helm/micold/templates/_helpers.tpl` | T008 | review A1, A4: the chart writes limits the listener can read and refuses the others |
| `crates/micold-orchestrator/src/fleet/provisioning/fake_cluster.rs` (not touched) | T017 | it is the listener's fake; its read of the kind comes with its reader in M2 (ledger D29) |
