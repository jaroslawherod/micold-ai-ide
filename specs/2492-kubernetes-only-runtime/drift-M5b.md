# Drift record, M5b

Recorded at the close (M13). M5b was not built from this plan: issue #2838 (PR #2853, fadcc0e604) removed
the sidecar mode together with the fixed daemons and the static-pod mode (ledger decision 8). Its diff is
therefore wider than T028 to T031.

Planned paths it did not touch: `contracts/chart-values.md` is this spec's own contract; `e2e_link.rs`
(`crates/micold-daemon/src/e2e_link.rs`) stays, because the kind suites still use `micold-daemon e2e-link` (it is
in `crates/micold-orchestrator` now); `docs/user-guide/kubernetes-daemons.md` was rewritten in M12. `.test.sh` is
a misread of a file pattern in a task.

`chart-daemon-pods.test.sh` held FR-019's rendering check (no volume name in both pod specs). The chart
renders no daemon pod any more, so there is nothing left to render; the orchestrator creates the pods.

| Path | Reason |
|---|---|
| .github/workflows/ci.yml | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-core/src/orchestrator/provisioning/pod.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-daemon/src/orchestrator/mod.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-daemon/src/setup.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-daemon/tests/pod_unreachable.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/src/cluster.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/src/daemons.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/src/lib.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/src/mcp_tools.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/coordinator/board.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/coordinator/harness.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/coordinator/tools.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/restart/pod_recovery.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/restart/shutdown.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/b_flow.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/flow.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/git_author.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/issue_tracker.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/main.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/mcp_resume.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/migration.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/pairs.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/project_mcp.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/registry_sync.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/relay.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/restart_refresh.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/resume.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/stateless.rs | #2838: fixed daemons and the static-pod mode removed |
| crates/micold-e2e/tests/tokens/support.rs | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/README.md | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/ci/daemon-pods.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/ci/e2e.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/ci/local-fakes.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/ci/overlays/local.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/ci/pod-mode.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/ci/prod.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/ci/provisioner.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/ci/tokens.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/templates/_helpers.tpl | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/templates/daemon-statefulset.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/templates/hostdata-volumes.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/helm/micold/templates/orchestrator-config.yaml | #2838: fixed daemons and the static-pod mode removed |
| deploy/kind/e2e.yaml | #2838: fixed daemons and the static-pod mode removed |
| docs/development/kube-e2e.md | #2838: fixed daemons and the static-pod mode removed |
| docs/user-guide/kubernetes-install.md | #2838: fixed daemons and the static-pod mode removed |
| docs/user-guide/web-client.md | #2838: fixed daemons and the static-pod mode removed |
| scripts/chart-daemon-env.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/ci-e2e-map.txt | #2838: fixed daemons and the static-pod mode removed |
| scripts/ci-kind-checks.txt | #2838: fixed daemons and the static-pod mode removed |
| scripts/ci-kube-shards.json | #2838: fixed daemons and the static-pod mode removed |
| scripts/e2e-kind-common.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/e2e-kind-daemons.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/e2e-kind-listener.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/e2e-kind-prod.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/e2e-kind.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/image-binaries.list | #2838: fixed daemons and the static-pod mode removed |
| scripts/lib/local-stack-secrets.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/local-stack-kind.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/tests/chart-daemon-pods.test.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/tests/chart-defaults.test.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/tests/chart-provisioner.test.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/tests/check-removed-paths.test.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/tests/ci-plan.test.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/tests/e2e-images.test.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/tests/e2e-kind.test.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/tests/local-stack-kind.test.sh | #2838: fixed daemons and the static-pod mode removed |
| scripts/tests/local-stack-secrets.test.sh | #2838: fixed daemons and the static-pod mode removed |
