# Plan drift, M4

`plan-drift.sh` reports one UNPLANNED and two MISSING paths for M4. None is a gap.

| Path | Why |
|---|---|
| `deploy/helm/micold/templates/_helpers.tpl` (UNPLANNED) | T035 names the `micold.databaseSecret` helper change; the script's path match skips the leading underscore. It also holds the exactly-one database rule (T032) and the NetworkPolicy peer and prerequisite helpers |
| `contracts/chart-values.md` (MISSING) | T032 names it relative to the feature directory; the M4 keys (`networkPolicy.*`, `serviceMonitor.*`, `cloudnativepg.*`) were already in it from the plan, and the implementation matches them, so it needs no edit |
| `chart-check.sh` (MISSING) | T036 only runs it over the new `ci/policy.yaml`; `scripts/chart-check.sh` picks up every `ci/*.yaml` and needs no change |
| `scripts/tests/chart-local.test.sh` (UNPLANNED, found at close) | One line: its assertion on the refusal text of `state.mode=postgres` without a database follows the new exactly-one rule (T032) that changed the message; review fix 98e4d4a82. No behaviour change |
