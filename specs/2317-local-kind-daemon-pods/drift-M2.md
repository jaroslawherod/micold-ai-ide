# Plan drift, M2

| Path | Reason |
|---|---|
| ci/e2e.yaml | T016 renders the chart with it (`-f ci/e2e.yaml -f ci/tokens.yaml`); not a file to change |
| ci/local.yaml | T013/T014 render with it; the daemons' resources come from values.yaml defaults, so it is unchanged |
| ci/tokens.yaml | T016 renders with it; its three daemons take the defaults, so it is unchanged |
| contracts/chart-values.md | cited by T018/T019 as the contract to implement, not a file to change |
