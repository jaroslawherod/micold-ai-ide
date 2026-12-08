# Contract: work orders and daemon-held tokens

## Capabilities (FR-025, D7)

`LinkAnnouncement.capabilities`: daemon sends `work-order/1` and (M5b) `task-token/1` (a token field in an order, the `clone` kind, `TokenUpdate`, `TokenRevoke`, `EndTask`); built as drift-M5b.md says: no `WorkOrderAck`, the order is answered as the operation it is; the orchestrator's verdict carries
`migration/1` in `LinkVerdict::Accepted { capabilities }` (new field, `serde(default)`; D7). A peer
whose protocol version is in `MIN_COMPATIBLE_PROTOCOL_VERSION..=PROTOCOL_VERSION` links (D13); a new
message is sent to a peer only after it announced the matching capability. Absent: the older behaviour (old daemon: orchestrator keeps its projection, starts work
the old way with no token, answers reads itself, client shows "per-project tokens need a newer
daemon"; old orchestrator: daemon uploads nothing and keeps its files).

## Messages (orchestrator to daemon is `ClientMsg`, daemon to orchestrator `DaemonMsg`)

| Message | Fields | Effect |
|---|---|---|
| `ClientMsg::WorkOrder` | `WorkOrder` (data-model.md) | daemon creates the worktree and runs the task; stores `token` in memory under `task_id`; creates the task socket |
| `DaemonMsg::WorkOrderAck` | `task_id`, `ok` or `{code, message}` | `running` or failure; failure never starts work with a wrong or stale token (edge case: delivery failure) |
| `ClientMsg::TokenUpdate` | `token_name`, `value`, `task_ids` | replace the held value before the next helper answer |
| `ClientMsg::TokenRevoke` | `token_name`, `task_ids` | drop it; the helper then fails naming the token |
| `ClientMsg::EndTask` | `task_id` | drop the holding, remove the socket directory |
| `ClientMsg::ListHeldTokens` / `DaemonMsg::HeldTokens` | rows `{token_name, project, task_id}` | FR-017 |

All carry `SecretToken` where a value appears; formatting any message prints `<redacted>`.
`PROTOCOL_VERSION` is bumped with the first of these (M5a); the compatible range (D13) is already in place from M1;
`SCHEMA_HASH` follows from the types.

## Jira settings in the order (#2126 M8, FR-023)

`WorkOrder.jira: Option<ProjectJira>` (`{connection?: {site, project_key, email}, base_url?}`, never a
token), set on every order kind from the registry once migration step 2 or an edit stored it. The
daemon checks it by its own rules and makes it the project's Jira connection and base URL in its
settings before the work (each part written only when it differs), once the order passed its own
checks and its task is held, and only for a project it lists, so a refused order applies nothing
(review A F4, A2 F1); settings it
would refuse refuse the order. A clone order's settings are not applied (the project's next order
applies them, review A F8). Absent (`serde(default)`, an older orchestrator or a project never set), the daemon keeps
its own. The orchestrator's verdict carries `migration/2` beside `migration/1`; the daemon announces
`migration/2`. Protocol 108 → 109.

## Daemon-side use (FR-011)

Task environment: `MICOLD_TASK_ID`, `MICOLD_TASK_SOCK` (neither secret). The git credential helper
(`git_credential.rs`) and the `gh` shim (`gh_shim.rs`) connect to the socket and ask for the host's
credential (the shim then sets `GH_TOKEN` on that one `gh` child, D14); the answer is the holding for **that task**, or an error naming the missing or expired
token. The helper never reads another task's socket and never falls back to a global token. The
daemon process itself never runs `gh`; session `gh` is the real `gh` of the image (Dockerfile
`daemon` stage, installed in M3) invoked through the shim. Add-by-URL clone uses the same path with a `clone` task.

Sweep: on start the daemon removes `<runtime_dir>/tasks/`.

## Sub-epic D additions

- Capability `session-limits/1`: daemon announces `{limits: [cpu, memory, storage, pids]}` (only the
  enforceable ones, from its probe). Without it, any set limit is refused `limit_unsupported`.
- `WorkOrder.limits: Option<ResolvedLimits>` (`serde(default)`), sent only to a daemon with
  `session-limits/1`. The daemon refuses with `WorkOrderAck {code: limit_unsupported}` if its probe
  changed since announcing; it never starts the session without its limits.
- `DaemonMsg::SessionUsage { task_id, cpu_usec, memory_bytes, storage_bytes, pids }` every 30 s.
- `DaemonMsg::LimitHit { task_id, kind, at, detail }`; for `storage` the session is frozen.
- `ClientMsg::ResumeTask { task_id }`: re-check storage, unfreeze or reply `storage_still_over`.
- Pairing uses #1729's enrollment endpoint unchanged; `micold-daemon pair <link>` is the client side.


## Sub-epic E additions

- Capabilities: daemon announces `mcp-relay/1` and `session-env/1`. Without `mcp-relay/1` the order
  carries no `upstreams`. Without `session-env/1` the client notes the allowlist is not applied.
- `WorkOrder.upstreams: Vec<UpstreamGrant>` and `WorkOrder.env_allowlist: Vec<String>` (both
  `serde(default)`). `UpstreamGrant` carries `SecretToken`, redacted in every format. The daemon refuses
  with `WorkOrderAck {code: env_reserved, name}` for a reserved allowlist name. If it cannot bind the
  relay it does not refuse the order: it skips the upstream entries with `SkipReason::RelayUnavailable`
  and a visible notice naming each credential, and starts the session without them.
  `upstream_unsupported` is only the capability gap (no `mcp-relay/1`), raised by the orchestrator and
  shown by the client. It never starts the session with a stale or partial *environment*.
- `ClientMsg::UpstreamUpdate { upstream_name, value, task_ids }` and `ClientMsg::UpstreamRevoke {
  upstream_name, task_ids }`: same effect and lease as `TokenUpdate`/`TokenRevoke`.
- `DaemonMsg::HeldTokens` rows gain `kind: github | upstream` (`serde(default)` = `github`).
- `DaemonMsg::EnvNotice { names }`: after upgrade (FR-046), names only; resent on every link connect
  until `ClientMsg::EnvNoticeAck` arrives; the orchestrator shows one item per daemon.
- Relay (daemon loopback, not a link message): `http://127.0.0.1:<port>/u/<name>` with `Authorization:
  Bearer <relay token>`. Unknown, other-session or ended token: bare `403`. The relay drops the
  agent's `Authorization`, adds the credential's header, forwards to the credential's URL only, follows
  no redirect. Forwarded request headers are an allowlist (`Content-Type`, `Accept`, `Mcp-Session-Id`,
  `MCP-Protocol-Version`, `Last-Event-ID`); `Authorization`, `Cookie`, `Host` and hop-by-hop headers
  are dropped. The reply returns status, body and headers minus hop-by-hop, `Content-Length` and
  `Transfer-Encoding` (the reply is close-delimited unless the upstream gave a length). Limits: request
  body 4 MiB (`413`), chunked request `411`, 8 concurrent streams per task (`429`), connect 10 s and
  idle-read 60 s, no overall timeout. Unreachable upstream: `502` naming the credential; upstream
  `401`: returned with `X-Micold-Credential: <name>`.
- Task environment: `MICOLD_TASK_ID`, `MICOLD_TASK_SOCK` as before; the environment of the session and
  of a setup script is built by `session_env` (basics, daemon-set, allowlist) after `env_clear()`.
