# Plan drift, M3

`plan-drift.sh` reports two UNPLANNED and two MISSING paths for M3. None is a gap.

| Path | Why |
|---|---|
| `deploy/helm/micold/templates/_helpers.tpl` (UNPLANNED) | T024 names it (capability checks); the script's path match skips the leading underscore |
| `deploy/helm/micold/templates/deployment.yaml` (UNPLANNED) | the link-tls volume takes its Secret from `micold.linkTlsSecret`, so `certManager.link` can replace `link.tls.secret` (T027's Certificate writes the Secret the pod mounts) |
| `contracts/chart-values.md` (MISSING) | edited, under `specs/1740-kubernetes-deployment/` (T024 names it relative to the feature directory) |
| `ws.rs` (MISSING) | T021 only reads it; the verified paths are in the ledger's T021 record |
