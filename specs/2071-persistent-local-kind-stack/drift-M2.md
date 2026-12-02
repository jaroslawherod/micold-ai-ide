# Drift — #2071 M2

Files outside M2's task list (T016–T019) that the M2 PR (#2080) changes.

## Files outside the plan

| File | Why |
|---|---|
| `deploy/helm/micold/values.yaml` | New `postgres.password` (empty by default). After a cluster is recreated (T016–T018, FR-008) the chart's `lookup` of the old Secret finds nothing and would generate a new password, which the Postgres data kept on the host rejects. The local stack keeps the password in its data dir and passes it in. |
| `deploy/helm/micold/values.schema.json` | Schema property for `postgres.password`. |
| `deploy/helm/micold/templates/postgres.yaml` | Uses `postgres.password` when set, before the `lookup`/generate fallback. |

These are planned files (plan.md Project Structure, T001/T003) changed for a need M2's recreation
case exposed; no behaviour outside FR-008 was added.
