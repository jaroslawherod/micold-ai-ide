# Contract: Helm chart (FR-006, FR-019)

- `daemons.mode` is removed from `values.yaml` and `values.schema.json`; a values file that sets it fails `helm lint` and `helm template` with `daemons.mode was removed; pods are the only runtime`.
- Sidecar-only values and templates removed: the `range` in `templates/deployment.yaml`, the shared `run` emptyDir, `daemon-<i>` dirs on the orchestrator PVC, the socket-only branch of `files/seed-catalog.sh`.
- Render assertion in `scripts/tests/chart-daemon-pods.test.sh`: no volume name appears in both the orchestrator pod spec and a daemon pod spec.
- `scripts/tests/chart-local.test.sh` and `scripts/chart-check.sh` pass for every `ci/*.yaml` values file.
