# Data model: Web client - transcript read-only for viewers (#1736)

No stored data changes. Roles are stored today (`crates/micold-core/src/orchestrator/auth.rs`
`Role`, wire `UserRole` in `crates/micold-core/src/client_api/messages.rs`).

## Access (Rust, `micold-core::client_api::classify`)

| Variant | Meaning | Check in `ws.rs` | Viewer |
|---|---|---|---|
| `Read` | reads only | none | served |
| `Follow` (new) | opens or closes a stream of this socket, or reports its own view: `open_transcript`, `close_transcript`, `close_terminal`, `close_setup`, `report_view` | `refuse_drive` (daemon visible) | served |
| `Write` | changes a session, project, daemon, review, setup or settings | `authz::may_change(role)`, then `refuse_drive` | `forbidden` |
| `SettingsWrite` | owner only (unchanged) | `authz::may_write_settings` | `forbidden` (unchanged) |

Validation: `classify` stays an exhaustive match with no wildcard; its test asserts the `Follow`
set is exactly the five kinds above (FR-006's one list).

## Role rule (Rust, `micold-daemon::orchestrator::authz`)

`may_change(role: Role) -> bool`: `Owner` and `Operator` true, `Viewer` false.

## Server messages (Rust `ServerBody`, generated TypeScript)

| Message | Fields | When |
|---|---|---|
| `auth_ok` (now typed) | `user: {id: string, name: string, role: UserRole}` | once, after the first frame is accepted (unchanged wire shape) |
| `role_changed` (new) | `role: UserRole` | unsolicited, no `id`, when the role held for the connection differs from the last one sent |

## Caller role (TypeScript, `packages/protocol`)

`CallerRole = "owner" | "operator" | "viewer" | "unknown"`.

State transitions of `OrchestratorApi.caller` (real client):

| From | Event | To |
|---|---|---|
| (new API instance) | - | `unknown` |
| any | `auth_ok` with a known role | that role |
| any | `auth_ok` without a role or with an unknown one | `unknown` |
| any | `role_changed` | that role (unknown string -> `unknown`) |
| any | socket drop / reconnect | unchanged until the next `auth_ok` |

`mayChange(role)`: true only for `owner` and `operator` (so `unknown` fails closed, FR-002).

Mock (`createMockApi`): starts at `owner`; `MockControl.setRole(role)` moves it and notifies.
