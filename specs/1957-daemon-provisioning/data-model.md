# Data Model: Daemon provisioning in the orchestrator

Pure types in `micold_core::orchestrator::provisioning`; tables in migration `0012_provisioned_daemons.sql`
(SQLite and PostgreSQL, both with `tenant_id`, `COLLATE "C"` text as in `0009_upstream_credentials.sql`).

## ProvisionedDaemon (table `provisioned_daemons`)

| Field | Type | Notes |
|---|---|---|
| `tenant_id`, `id` | text, key | `id` is the `WireDaemonId` the orchestrator issues at add; it is the id the daemon enrolls under (token bound to it) |
| `name` | text | unique per tenant (edge: duplicate name names the existing daemon); 1 to 80 characters, no control characters |
| `kind` | `container` \| `ssh` \| `kubernetes` | the same strings as `Kind` in `daemon_config` and `DaemonDetail.kind` |
| `settings` | JSON text | the kind's `KindSettings` (below); never holds secret values |
| `desired` | `running` \| `stopped` | what the owner last asked |
| `state` | `ProvisionState` | below; the last known state |
| `attempt` | integer | counter of start attempts; the compare-and-set of D4 |
| `failure` | JSON text, nullable | `{step, cause, reason, elapsed_ms}` of the last failed attempt |
| `target_ref` | text, nullable | container id, remote state path or pod name the orchestrator created |
| `created_by`, `created_at`, `updated_at` | | owner user id and unix seconds |

### KindSettings (enum, one variant per kind)

- `Container { image: ImageChoice, limits: SandboxProfile limits (cpu, memory, pids, storage), ai_clis:
  AiCliSelection, credential_shares: Vec<CredentialShare> }` (806; the released daemon image is not an
  `ImageChoice` variant offered here).
- `Ssh { host, port, user, ai_clis: AiCliSelection }`; the generated key and the pinned host key are in
  `ssh_trust` below, never in `settings`.
- `Kubernetes { image, storage_size, storage_class: Option, cpu, memory, ai_clis: AiCliSelection,
  allowed_secrets: Vec<KubeCredential>, project_repo: Option<url> }` (686); the namespace is the chart's,
  never a field.

Validation (pure, returns every `FieldError { field, reason }`): non-empty name, known kind, non-empty
image or host, resource values positive numbers, port 1 to 65535, storage size a Kubernetes quantity.
Nothing is stored when any fails (edge: empty input).

### ProvisionState (closed enum)

`Stopped` | `Starting { step: Step, copy_percent: Option<u8>, since }` | `Running` | `Stopping` |
`Failed { failure }` | `VersionMismatch { daemon_version, supported }` | `Removing`.
Transitions: `Stopped|Failed -> Starting` (CAS), `Starting -> Running|Failed|Stopping`,
`Running|VersionMismatch -> Stopping -> Stopped`, `Stopped|Failed|Running|VersionMismatch -> Removing ->
(row deleted)`. `Running` is the orchestrator's belief; link health still comes from the registry
(`Health`), so a running provisioned daemon whose link is down shows offline from the registry and `Running`
from here (FR-022 re-link needs no state change).

## SshTrust (table `ssh_trust`, kind `ssh` only)

`tenant_id`, `daemon_id`, `public_key` (the line shown to the owner), `pending_fingerprints` (JSON list of
`algo:sha256` offered by the host, awaiting confirmation), `pinned_fingerprint` (nullable), `pinned_at`,
`pinned_by`. The private key is the owner-only file `<data_dir>/provisioning/<id>/id_ed25519`; the pinned
key is in `<data_dir>/provisioning/<id>/known_hosts`. Pin rule: `pinned_fingerprint` is set only by
`ConfirmHostKey` with a fingerprint equal to one of `pending_fingerprints`.

## StartAttempt (table `provision_attempts`)

`tenant_id`, `daemon_id`, `attempt`, `started_at`, `finished_at` nullable, `steps` JSON (ordered
`{step, state: pending|running|done|failed, started_at, finished_at}`), `output_tail` (last 40 install
lines, redacted), `created_resources` JSON (the persisted `AttemptLedger`: container id, state dir, pod,
PVC, secrets), `outcome` (`running|ok|failed|cancelled|interrupted`). Only the latest 5 attempts per daemon
are kept. Rollback reads `created_resources` and clears it.

## Entities from the spec

- **Provisioner** (trait, no table): `kind()`, `availability()`, `validate`, `create`, `start`, `stop`,
  `remove`, `state`; contracts/provisioner.md.
- **Provisioning credential**: the SSH key file, or the ServiceAccount token the REST adapter reads at call
  time; never read back through any API, never logged (`orchestrator/redact.rs` covers the new shapes).
- **Sessions namespace**: chart value `provisioner.namespace`, passed to the orchestrator as
  `[provisioning] pod_namespace`; the only namespace the adapter writes.
- **Audit entry**: existing `AuditStore` row; actions `provision.add|edit|start|stop|remove|confirm_host_key`,
  target the daemon id, detail `allowed` or `refused: <reason>` plus `leftovers` on remove.
