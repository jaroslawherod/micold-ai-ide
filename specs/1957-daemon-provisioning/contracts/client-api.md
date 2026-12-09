# Contract: client API additions

Defined in `crates/micold-core/src/client_api/messages.rs` (`RequestBody`, `ServerBody`, `Snapshot`), generated
into `packages/protocol/src/generated/client-api.ts` by `scripts/api-types.sh`, surfaced in
`packages/protocol/src/api.ts` (`OrchestratorApi`), mocked in `mock/`, implemented in `real/`.

## Requests (all `Access::Write` in `classify.rs`, so a viewer is refused by `may_drive`-style checks, and
every one calls `authz::may_provision(role)` = owner only, FR-004)

| Request | Reply | Notes |
|---|---|---|
| `ListProvisioners` | `Provisioners { kinds: [{kind, offered, reason?}] }` | read; any signed-in role may read so the client can hide actions; FR-024 |
| `ListProvisionedDaemons` | `ProvisionedDaemons { rows }` | read; the same rows as `Snapshot.provisioned`, for first load |
| `AddProvisionedDaemon { name, settings }` | `ProvisionedDaemon { row }` or `invalid_settings { fields: [{field, reason}] }` or `name_in_use { existing }` | validates, stores nothing on error; SSH returns the public key to authorize |
| `EditProvisionedDaemon { daemon, settings }` | `ProvisionedDaemon` | only in `Stopped` or `Failed`; refused `not_stopped` otherwise (US1 s4) |
| `StartProvisionedDaemon { daemon }` | `Ok` | refused `already_starting`, `kind_unavailable { reason }`, `host_key_not_confirmed`; progress via the snapshot |
| `StopProvisionedDaemon { daemon, confirm_sessions: Vec<SessionRef> }` | `Ok` or `confirmation_required { sessions }` | with active sessions the first call answers the list; the client repeats with it (FR-006) |
| `RemoveProvisionedDaemon { daemon, confirm: bool }` | `Removed { leftovers: [name] }` or `confirmation_required { will_delete: [name] }` | always confirms (FR-006); registry record removed even when the target is unreachable (FR-021) |
| `ScanHostKey { daemon }` | `HostKeys { fingerprints }` | SSH only; stores `pending_fingerprints` |
| `ConfirmHostKey { daemon, fingerprint }` | `Ok` | pins (FR-013); audited |
| `GetStartAttempt { daemon }` | `StartAttempt { steps, output_tail, failure }` | detail view only |
| `ReplaceProvisionedDaemon { daemon }` | `Ok` | only `VersionMismatch` with no sessions (FR-007a), else refused `has_sessions` |

`Snapshot.provisioned: Vec<ProvisionedSummary { id, name, kind, desired, state, step?, copy_percent?,
failure?, daemon_version?, supported_versions? }>`: no settings detail, no secret, no path.

## Errors and audit

Refusals use the existing `error {code: "refused", reason}` shape. Each request, allowed or refused, appends one
audit entry (`AuditStore::append`): `actor`, action (`provision.add|edit|start|stop|remove|replace|
scan_host_key|confirm_host_key`), target daemon id, detail `allowed` or `refused: <reason>` (FR-004, SC-002).
Redaction: `orchestrator/redact.rs` gains the new request bodies; replies never carry a key, token or
credential value.

## Upload endpoint (container archive, FR-012)

`PUT /api/provision/image-archive/<daemon-id>` on the orchestrator's HTTP listener with the session bearer of
an owner; body streamed to `<data_dir>/provisioning/<id>/image.tar` (owner-only, size cap
`[provisioning] max_archive_bytes`, default 8 GiB), reply `{bytes, sha256}`. A non-owner gets 403 and an audit
entry. `AddProvisionedDaemon` references the upload by the returned sha256.

## Web client surface

`OrchestratorApi` gains one method per request; `RealOrchestratorApi` sends them over the existing socket and
the upload over `fetch`; the mock keeps an in-memory provisioned list whose start walks the steps on a timer so
Playwright specs are deterministic (`apps/client/e2e/provisioned-daemons.spec.ts`).
