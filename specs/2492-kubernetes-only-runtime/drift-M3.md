# Plan drift, M3

| Path | Reason |
|---|---|
| deploy/helm/micold/ci/pod-mode.yaml | the values file T023 names by directory (`deploy/helm/micold/ci/`) |
| scripts/tests/e2e-kind.test.sh | the harness's own cases for the pod-mode step added to `scripts/e2e-kind.sh` (T023) |
