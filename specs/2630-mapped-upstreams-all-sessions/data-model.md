# Data model: mapped MCP upstreams in every session (#2630)

## BindingNotice (new, `crates/micold-core/src/mcp/binding.rs`, wire)

Why the last start of a session left out some or all MCP servers (FR-010, FR-011). Serde enum,
`#[serde(tag = "kind", rename_all = "snake_case")]`, `schemars::JsonSchema` for the generated
client types. Never carries a token or a credential value.

| Variant | Fields | From `SkipReason` |
|---|---|---|
| `disabled` | — | `Disabled` |
| `unsupported` | `reason: String` | `Unsupported(&str)` |
| `name_taken` | `file: PathBuf` | `NameTaken(path)` |
| `server_unavailable` | — | `ServerUnavailable` |
| `write_failed` | `error: String` | `WriteFailed(e)` |
| `unbound_at_start` | — | `UnboundAtStart` |
| `relay_unavailable` | `upstreams: Vec<String>` | `RelayUnavailable(names)` |

`impl From<&SkipReason> for BindingNotice`. Lifetime: set at each start (non-respawn and respawn),
`None` after a fully bound start, removed with the session (FR-010, D4).

## SessionSummary.binding_notice (daemon wire) and client API session

- `micold_core::protocol::messages::SessionSummary`: `#[serde(default)] pub binding_notice:
  Option<BindingNotice>`, live only, filled where `env_received` is (`state.rs`, summary build).
- `micold_core::client_api::messages` session: same field (`bindingNotice` in TypeScript),
  copied in `orchestrator/directory.rs` beside `env_received`.
- Daemon memory: `Inner.binding_notices: HashMap<SessionId, BindingNotice>`, removed where
  `env_received` is removed.

## Location task upstream holding (existing, `UpstreamHoldings`)

Keyed by `TaskId::for_location`; one relay token per (location task, upstream), shared by the
sessions of the location (FR-002 as amended, FR-005). `hold` on a re-order keeps tokens of
upstreams still mapped, mints new ones, drops unmapped ones (FR-009). Ends with the location's last
session (FR-012). No field changes.

## RestartSession (new client API request)

`RequestBody::RestartSession { daemon: String, session: String }`, answered `ok`; see
[contracts/client-api.md](contracts/client-api.md).

## D11: wire and client types of the notice

The daemon wire type `micold_core::mcp::binding::BindingNotice` is externally tagged (postcard
cannot decode internally tagged enums) and is carried in `SessionSummary.binding_notice`. The client
API type `client_api::messages::ClientBindingNotice` is tagged by `kind`, with `file` as a string,
and is built `From<&BindingNotice>` in `orchestrator/directory.rs`. The client JSON is unchanged
from [contracts/client-api.md](contracts/client-api.md).
