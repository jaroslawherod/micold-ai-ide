# Contract: work orders and daemon-held tokens

## Capabilities (FR-025, D7)

`LinkAnnouncement.capabilities`: daemon sends `work-order/1`; the orchestrator's verdict carries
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
