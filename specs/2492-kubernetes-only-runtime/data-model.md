# Data model

## Daemon runtime (`daemons.rs`, `daemon_config::Kind`)

| Today | After M6 | Notes |
|---|---|---|
| `DaemonRuntime::{Host, Container, Ssh, Kubernetes, Unsupported}` | `Kubernetes`, `Unsupported { original: serde_json::Value }` | `Host/Container/Ssh` entries deserialise into `Unsupported` and serialise back byte-equal (FR-008). Rule: an entry is never started when `Unsupported`; UI label "runtime no longer supported". |
| `daemon_config::Kind` (`host`, `ssh`, `container`, `kubernetes`) | `Kubernetes` only | Missing or other `kind` is a start-up error (FR-003). |

## Retired settings keys (FR-018)

| Key | File | Migration (M2) | After M6 |
|---|---|---|---|
| `sandbox` (SandboxProfile) | settings | removed | start-up error naming key |
| `container_name` | settings, registry entries of kind container | removed from settings; registry entries kept (FR-008) | error if in settings |
| image namespace / `image` | settings, `daemon.toml` | removed | error |

State: `present -> migrated (key removed, .bak written) -> absent`. Idempotent: running twice changes nothing.

## K2 destinations (FR-002)

| Item | New module (new files marked) |
|---|---|
| `Bytes`, `MilliCpus`, `DEFAULT_*` | `daemon_resources.rs` |
| `SecretsBase`, `relink_ai_cli_sign_ins`, `ai_cli_sign_in_links`, `CredentialLayout` | `ai_cli_sign_in.rs` (new) |
| `sign_in_dir`, `POD_ENV` | `pod_env.rs` (new) |
| `KubeSettings` | `kube_settings.rs` (new) |
| `LinkStatusReport`, `STATUS_FILE`, `STATUS_VERSION` | `link_status.rs` (new) |
| `Backoff`, `MAX_DELAY` | `backoff.rs` (new) |
| `CancelToken` | `cancel.rs` (new) |
| `CONTAINER_DATA_DIR` | daemon crate, beside `supervisor.rs` (or K2b, see research R3) |

## Client API (FR-007)

Messages removed are listed in [contracts/client-api-removals.md](contracts/client-api-removals.md). No new entities.
