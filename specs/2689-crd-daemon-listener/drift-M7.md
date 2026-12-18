# Plan drift, M7 (PR #2706)

`scripts/autopilot/plan-drift.sh specs/2689-crd-daemon-listener M7 223e91f 6ca01e4`, run by the
close unit. No drift adds unbuilt or unplanned behaviour; every path below is one of these:

- **Naming only.** tasks.md names the path relative to the chart (`templates/…`, `ci/…`) or with a
  brace group (`crds/{daemontemplates,daemoninstances}.yaml`, `provisioning/{crd,fake_instances}.rs`,
  `templates/{listener-deployment,listener-credential,daemontemplate}.yaml`, `templates/{listener-rbac,provisioner-crd-rbac}.yaml`
  and the edits to the existing provisioner templates in T019), which the script does not expand.
  - `deploy/helm/micold/crds/daemoninstances.yaml`, `deploy/helm/micold/crds/daemontemplates.yaml` (T007)
  - `crates/micold-daemon/src/orchestrator/provisioning/fake_instances.rs` (T015)
  - `deploy/helm/micold/templates/daemontemplate.yaml`, `deploy/helm/micold/templates/listener-credential.yaml`,
    `deploy/helm/micold/templates/listener-deployment.yaml`, `deploy/helm/micold/values.schema.json` (T018)
  - `deploy/helm/micold/templates/listener-rbac.yaml`, `deploy/helm/micold/templates/provisioner-crd-rbac.yaml`,
    `deploy/helm/micold/templates/provisioner-rbac.yaml`, `deploy/helm/micold/templates/deployment.yaml`,
    `deploy/helm/micold/templates/networkpolicy.yaml`, `deploy/helm/micold/templates/_helpers.tpl` (T018, T019:
    orchestrator env, egress to the API server for the listener, shared helpers)
  - `deploy/helm/micold/templates/NOTES.txt` (T035, decision D4/D5: the defaulted provisioner warns)
  - `deploy/helm/micold/ci/local-sidecar.yaml`, `deploy/helm/micold/ci/policy.yaml`, `deploy/helm/micold/ci/prod.yaml`,
    `deploy/helm/micold/ci/overlays/local.yaml` (T034, T035, T036: values files that assumed the provisioner off, or
    the local stack's overlay that enables it; the handover moved T036 onto `ci/overlays/local.yaml`)
- **Module wiring the tasks imply.** `crates/micold-core/src/daemon_instance/mod.rs` (T003 to T006 module root),
  `crates/micold-daemon/src/listener/mod.rs` and `crates/micold-daemon/src/listener/run.rs` (T014 listener
  mode loop), `crates/micold-daemon/src/orchestrator/provisioning/mod.rs` (T015 module, T017 backend switch),
  `crates/micold-daemon/Cargo.toml` (kube and k8s-openapi features for the listener),
  `crates/micold-daemon/src/orchestrator/config.rs` (T013 `listener.enabled` and T017 backend settings).
- **Helpers widened for reuse** (T012 "expose helpers `pub(crate)` only if needed"):
  `crates/micold-core/src/orchestrator/provisioning/settings.rs` (`is_quantity`),
  `crates/micold-daemon/src/orchestrator/provisioning/pod.rs` (`PodProgress`, `classify_pod`). The core
  `crates/micold-core/src/orchestrator/provisioning/pod.rs` is MISSING because T012 reuses it unchanged.
- **Endpoint placement.** `crates/micold-daemon/src/orchestrator/enroll_http.rs` holds the `listener_slot`
  where T013's `/listener/v1` router attaches, and the process-wide rustls provider install the
  `kube::Client` needs; `crates/micold-daemon/tests/enroll_http.rs`, `crates/micold-daemon/tests/kube_client_tls.rs`
  and `crates/micold-daemon/tests/support/enroll_rig.rs` test that.
- **FR-009 attempt refund** (review A round 1 fix, test-first): `crates/micold-daemon/src/orchestrator/db/provisioned.rs`
  (`release_attempt`), `crates/micold-daemon/src/orchestrator/provisioning/supervisor.rs`,
  `crates/micold-daemon/tests/provisioned_store.rs`, `crates/micold-daemon/tests/provisioning_supervisor.rs`,
  `crates/micold-daemon/tests/provisioning_minter.rs`, `crates/micold-daemon/tests/kube_adapters.rs`.
- **Tests of the planned behaviour:** `crates/micold-daemon/tests/orchestrator/dispatch.rs` (T014 `listener`
  argument), and the fixtures of T008's admission cases:
  `crates/micold-core/tests/fixtures/daemon_instance/accepted.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/pruned-command.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/pruned-env.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/pruned-hostPath.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/pruned-image.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/pruned-privileged.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/pruned-serviceAccountName.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/pruned-volumes.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/rejected-coordinator-with-parent.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/rejected-daemon-id-space.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/rejected-no-template-ref.yaml`
  `crates/micold-core/tests/fixtures/daemon_instance/rejected-worker-without-parent.yaml`
- **Kind e2e and local stack** (T026, T036): `scripts/e2e-kind-listener.sh` (the listener shard's steps, split
  out of `scripts/e2e-kind.sh`), `scripts/e2e-kind-local.sh`, `scripts/local-stack-kind.sh`, `scripts/e2e-inventory.txt`,
  `scripts/tests/chart-local.test.sh`, `scripts/tests/chart-provisioner.test.sh`, `scripts/tests/e2e-images.test.sh`,
  `scripts/tests/local-stack-kind.test.sh`.
- **Docs** (T032): `docs/user-guide/kubernetes-daemons.md` (overview page linking the two new pages),
  `docs/user-guide/web-client.md` (the provisioner row of the local stack table), `docs/SUMMARY.md` (entries
  for the new pages).
- **Spec documents named as inputs, not targets:** `contracts/chart-values.md`, `data-model.md`, `quickstart.md`
  (MISSING because they live under `specs/`, which the diff comparison leaves out).
