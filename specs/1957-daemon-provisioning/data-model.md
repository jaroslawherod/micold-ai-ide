# Data Model: Daemon provisioning in the orchestrator

Pure types in `micold_core::orchestrator::provisioning`; tables in migration `NNNN_provisioned_daemons.sql` (next free number; 0016 on the branch)
(SQLite and PostgreSQL, both with `tenant_id`, `COLLATE "C"` text as in `0009_upstream_credentials.sql`).

## ProvisionedDaemon (table `provisioned_daemons`)

| Field | Type | Notes |
|---|---|---|
| `tenant_id`, `id` | text, key | `id` is the `WireDaemonId` the orchestrator issues at add; the daemon enrolls under it (token bound to it) |
| `name` | text | unique per tenant (duplicate name names the existing daemon); 1 to 80 characters, no control characters |
| `kind` | `kubernetes` | closed enum with one variant, the string `Kind` uses in `daemon_config` and `DaemonDetail.kind` |
| `settings` | JSON text | `KubernetesSettings` (below); never holds secret values |
| `desired` | `running` \| `stopped` | what the owner last asked |
| `state` | `ProvisionState` | below; the last known state |
| `attempt` | integer | counter of start attempts; the compare-and-set of D4 |
| `failure` | JSON text, nullable | `{step, cause, reason, elapsed_ms}` of the last failed attempt |
| `target_ref` | text, nullable | the pod name the orchestrator created |
| `created_by`, `created_at`, `updated_at` | | owner user id and unix seconds |

### KubernetesSettings

`{ image, storage_size, storage_class: Option, cpu, memory, allowed_secrets: Vec<AllowedSecret>,
project_repo: Option<url> }`. The namespace is the chart's, never a field. `image` defaults to the chart's
daemon image. Validation (pure, returns every `FieldError { field, reason }`): non-empty name, non-empty
image, resource values positive numbers, storage size a Kubernetes quantity. Nothing is stored when any fails.

### ProvisionState (closed enum)

`Stopped` | `Starting { step, since }` | `Running` | `Stopping` | `Failed { failure }` |
`VersionMismatch { daemon_version, supported }` | `Removing`. Transitions: `Stopped|Failed -> Starting` (CAS),
`Starting -> Running|Failed|Stopping`, `Running|VersionMismatch -> Stopping -> Stopped`,
`Stopped|Failed|Running|VersionMismatch -> Removing -> (row deleted)`. `Running` is the orchestrator's belief;
link health comes from the registry (`Health`), so FR-022 re-link needs no state change.

Steps: `CreateSecrets`, `CreateVolume`, `CreatePod`, `AwaitPod`, `AwaitLink`, `VersionCheck`.

## StartAttempt (table `provision_attempts`)

`tenant_id`, `daemon_id`, `attempt`, `started_at`, `finished_at` nullable, `steps` JSON (ordered
`{step, state: pending|running|done|failed, started_at, finished_at}`), `created_resources` JSON (the persisted
`AttemptLedger`: pod, PVC, Secrets), `outcome` (`running|ok|failed|cancelled|interrupted`). Only the latest 5
attempts per daemon are kept. Rollback reads `created_resources` and clears it. The scrubbed `output_tail` column stays internal (not on the wire; `StartAttempt` carries steps and failure only).

## Entities from the spec

- **Provisioner** (trait, no table): `kind()`, `availability()`, `validate`, `create`, `start`, `stop`,
  `remove`, `state`; contracts/provisioner.md.
- **Provisioning credential**: the ServiceAccount token the REST adapter reads at call time; never read back
  through any API, never logged.
- **Sessions namespace**: chart value `provisioner.namespace`, passed as `[provisioning] pod_namespace`.
- **Audit entry**: existing `AuditStore` row; actions `provision.add|edit|start|stop|remove|replace`, target the
  daemon id, detail `allowed` or `refused: <reason>` plus `leftovers` on remove.
