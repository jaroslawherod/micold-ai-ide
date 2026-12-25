# Plan drift, M1

What `scripts/autopilot/plan-drift.sh` reports. tasks.md writes `chart/` for `deploy/helm/micold/` and `e2e/` for `crates/micold-e2e/`, which the script
does not know, so most rows are that.

| Path | Task | Reason |
|---|---|---|
| `.specify/feature.json` | all | the pointer to the feature in work |
| `crates/micold-e2e/src/fleet/mod.rs` | T001, T002 | named `e2e/src/fleet/mod.rs` there |
| `crates/micold-e2e/src/fleet/network_policy.rs` | T005, T012, T013 | the check's command as the notes print it, and the policy deleted and put back; shared by `d2` and `r3` (plan D6) |
| `crates/micold-e2e/tests/policy/daemons.rs` | T005, T012 | named `e2e/tests/policy/daemons.rs` there |
| `crates/micold-e2e/tests/workers/reach.rs` | T009, T013, T016 | named `e2e/tests/workers/reach.rs` there |
| `deploy/chart-schemas/pod_v1.json` | T011 | the schema that `chart-check.sh` validates the first bare `Pod` of the chart with; a copy of the published one, like its neighbours |
| `deploy/helm/micold/README.md` | T019, T021 | named `chart/README.md` there |
| `deploy/helm/micold/ci/policy.yaml` | T004 | named `chart/ci/policy.yaml` there |
| `deploy/helm/micold/templates/NOTES.txt` | T011, T015 | named `chart/templates/NOTES.txt` there |
| `deploy/helm/micold/templates/_daemon-policy.tpl` | T004, T007 | named `chart/templates/_daemon-policy.tpl` there |
| `deploy/helm/micold/templates/tests/daemon-policy-check.yaml` | T011 | named `chart/templates/tests/daemon-policy-check.yaml` there |
| `deploy/helm/micold/values.schema.json` | T004, T007 | named `chart/values.schema.json` there |
| `deploy/helm/micold/values.yaml` | T004, T007, T021 | named `chart/values.yaml` there |
| `deploy/helmfile.yaml.gotmpl` | T005, T008, T018 | named there; the script cuts the name at `.yaml` |
| `.github/workflows/ci.yml` | T018 | the comment and the step name that list the local stack's rows; no job changes |
| `scripts/ci/ci-kind-checks.txt` | T005, T009, T012, T013, T016, T018 | the rows of the new checks |
| `scripts/e2e/e2e-kind.sh` | T009 | removes the stand-ins' containers when a failure left them |
| `scripts/lib/helmfile.sh` | T018 | `helmfile_template`: the owner's file is rendered before anything is changed, so a file that is not valid stops the start first |
| `scripts/tests/chart-conformance.test.sh` | T011 | renders without the test hooks, which `chart-policy.test.sh` checks |
| `scripts/tests/chart-defaults.test.sh` | T011 | as above |
| `scripts/tests/chart-provisioner.test.sh` | T011 | as above |
| `scripts/tests/local-stack-tools.test.sh` | T018 | the Helm version of the new mise task equals the pinned one |

Named in tasks.md and not a changed path of that name:

| Name | Reason |
|---|---|
| `.../network_policy.rs` | `crates/micold-e2e/src/fleet/network_policy.rs`, changed |
| `.../outside.rs` | `crates/micold-e2e/src/fleet/outside.rs`, changed |
| `chart/README.md` | `deploy/helm/micold/README.md`, changed |
| `chart/ci/policy.yaml` | `deploy/helm/micold/ci/policy.yaml`, changed |
| `chart/templates/NOTES.txt` | `deploy/helm/micold/templates/NOTES.txt`, changed |
| `chart/templates/daemon-networkpolicy.yaml` | `deploy/helm/micold/templates/daemon-networkpolicy.yaml`, changed |
| `chart/templates/tests/daemon-policy-check.yaml` | `deploy/helm/micold/templates/tests/daemon-policy-check.yaml`, changed |
| `chart/values.schema.json` | `deploy/helm/micold/values.schema.json`, changed |
| `chart/values.yaml` | `deploy/helm/micold/values.yaml`, changed |
| `contracts/chart-values.md` | a document of this feature that the task links; written with the plan |
| `contracts/local-stack.md` | a document of this feature that the task links; written with the plan |
| `contracts/policy-check.md` | a document of this feature that the task links; written with the plan |
| `deploy/helmfile.yaml` | `deploy/helmfile.yaml.gotmpl`, changed |
| `e2e/src/fleet/mod.rs` | `crates/micold-e2e/src/fleet/mod.rs`, changed |
| `e2e/src/fleet/outside.rs` | `crates/micold-e2e/src/fleet/outside.rs`, changed |
| `e2e/src/fleet/probe.rs` | `crates/micold-e2e/src/fleet/probe.rs`, changed |
| `e2e/tests/policy/daemons.rs` | `crates/micold-e2e/tests/policy/daemons.rs`, changed |
| `e2e/tests/policy/main.rs` | `crates/micold-e2e/tests/policy/main.rs`, changed |
| `e2e/tests/policy/probe.rs` | moved to `crates/micold-e2e/src/fleet/probe.rs` (T001) |
| `e2e/tests/workers/reach.rs` | `crates/micold-e2e/tests/workers/reach.rs`, changed |
| `network-policy.yaml` | the owner's file in the data directory; never in the repository |
| `quickstart.md` | a document of this feature that the task links; written with the plan |
| `templates/networkpolicy.yaml` | T004 says that it stays unchanged |
