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
| `AddProvisionedDaemon { name, settings }` | `ProvisionedDaemon { row }` or `invalid_settings { fields: [{field, reason}] }` or `name_in_use { existing }` | validates, stores nothing on error |
| `EditProvisionedDaemon { daemon, settings }` | `ProvisionedDaemon` | only in `Stopped` or `Failed`; refused `not_stopped` otherwise (US1 s4) |
| `StartProvisionedDaemon { daemon }` | `Ok` | refused `already_starting`, `kind_unavailable { reason }`; progress via the snapshot |
| `StopProvisionedDaemon { daemon, confirm_sessions: Vec<SessionRef> }` | `Ok` or `confirmation_required { sessions }` | with active sessions the first call answers the list; the client repeats with it (FR-006) |
| `RemoveProvisionedDaemon { daemon, confirm: bool }` | `Removed { leftovers: [name] }` or `confirmation_required { will_delete: [name] }` | always confirms (FR-006); registry record removed even when the target is unreachable (FR-021) |
| `GetStartAttempt { daemon }` | `StartAttempt { steps, output_tail, failure }` | detail view only |
| `ReplaceProvisionedDaemon { daemon }` | `Ok` | only `VersionMismatch` with no sessions (FR-007a), else refused `has_sessions` |

`Snapshot.provisioned: Vec<ProvisionedSummary { id, name, kind, desired, state, step?,
failure?, daemon_version?, supported_versions? }>`: no settings detail, no secret, no path.

## Errors and audit

Refusals use the existing `error {code: "refused", reason}` shape. Each request, allowed or refused, appends one
audit entry (`AuditStore::append`): `actor`, action (`provision.add|edit|start|stop|remove|replace`), target daemon id, detail `allowed` or `refused: <reason>` (FR-004, SC-002).
Redaction: `orchestrator/redact.rs` gains the new request bodies; replies never carry a key, token or
credential value.

## Web client surface

`OrchestratorApi` gains one method per request; `RealOrchestratorApi` sends them over the existing socket;
the mock keeps an in-memory provisioned list whose start walks the steps on a timer so
Playwright specs are deterministic (`apps/client/e2e/provisioned-daemons.spec.ts`). There is no upload endpoint and no key or fingerprint
request: the container, SSH-host and archive features are dropped.
