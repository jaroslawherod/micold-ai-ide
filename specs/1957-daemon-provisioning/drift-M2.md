# M2 plan drift

- `deploy/helm/micold/templates/_helpers.tpl`: two helpers, the pod's one ServiceAccount (the provisioner's, else the Edge controller's) and the sessions namespace default.
- `deploy/helm/micold/templates/deployment.yaml`: `serviceAccountName` and the two `MICOLD_PROVISION_*` env vars (T024's env, in the file that holds the container).
- `deploy/helm/micold/templates/edge-controller-rbac.yaml`: its RoleBinding subject follows the shared ServiceAccount helper, since a pod has one account.
- `deploy/helm/micold/values.yaml`: the `provisioner` keys (T024 names the values).
- `scripts/tests/chart-provisioner.test.sh`: a new test script instead of growing `chart-conformance.test.sh` (which tests other invariants); `chart-check.sh` runs it.
- `scripts/tests/chart-conformance.test.sh`: not changed, for the reason above.
