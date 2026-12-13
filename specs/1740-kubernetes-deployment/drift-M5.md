# Plan drift, M5

`plan-drift.sh` reports UNPLANNED and MISSING paths for M5. None is a gap.

| Path | Why |
|---|---|
| `crates/micold-e2e/tests/policy/{egress,ingress,probe}.rs` (UNPLANNED) | T046 names `policy/main.rs`; its tests and probe-pod helper are split into modules |
| `deploy/e2e/gateway.yaml` (UNPLANNED) | Gateway, EnvoyProxy NodePort patch and routes for T040/T043 |
| `deploy/helm/micold/ci/policy-e2e.yaml` (UNPLANNED) | the values file T045's script installs |
| `scripts/e2e-kind-common.sh` (UNPLANNED) | helpers shared by the T043 and T045 scripts |
| `scripts/e2e-kind.sh`, `.gitattributes` (UNPLANNED) | the existing harness must skip the `policy` and `gateway` suite dirs; the new scripts are `micold-kube` paths for T044/T047 gating |
| `scripts/ci-complete-verdict.sh` and its test, `scripts/tests/install-kube-tools.test.sh` (UNPLANNED) | the two new jobs join `ci complete`; T039 changes the install script's test |
| `crates/micold-e2e/tests/gateway/main.rs` (MISSING) | T042, deferred by D11 until #1742 merges |

The example runs `/usr/local/bin/micold-daemon` (published daemon image); the e2e daemon image has `/micold-daemon`, so the later T042 unit seds the path when it applies the example.
