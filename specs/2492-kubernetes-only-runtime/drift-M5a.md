# Drift record, M5a

Recorded at the close (M13). The tasks name the chart default; these files state or test the same default.

| Path | Reason |
|---|---|
| deploy/helm/micold/templates/_helpers.tpl | its comment names the new default, and a count of 0 renders no daemon (T028c) |
| deploy/helm/micold/ci/local.yaml, deploy/helm/micold/ci/tokens.yaml | set the old mode explicitly, so their suites keep it (T028c) |
| deploy/helm/micold/README.md, docs/user-guide/kubernetes-install.md | name the default (T028c) |
| scripts/tests/chart-daemon-pods.test.sh | selects `sidecar` for its sidecar check, now that it is not the default (T028d) |
