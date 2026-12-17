# Plan drift, M2

| Path | Reason |
|---|---|
| `crates/micold-core/src/protocol/messages.rs` | The `EdgeMcp { frame }` arms of `DaemonMsg` and `OrchestratorMsg`: the link frames that carry MCP requests, responses and cancels between orchestrator and edge (T022, T023). |
| `crates/micold-daemon/Cargo.toml` | `[[test]]` entries for `edge_mcp_proxy` and `edge_relay` (the crate has `autotests = false`; T020, T021). |
| `crates/micold-daemon/src/orchestrator/directory.rs` | The work-order builder T024 names: grants for the edges' servers are minted into the order's `upstreams` for a daemon that announces the MCP relay, and a re-sent order replaces the task's grants (research R4). |
| `crates/micold-daemon/src/orchestrator/task_book.rs`, `crates/micold-daemon/src/orchestrator/mod.rs` | The "revoked at task end" half of T024: an end hook on the task book, wired in `mod.rs` to `EdgeProxy::revoke_task`, runs when a task row ends or its daemon is forgotten. |
| `crates/micold-daemon/src/orchestrator/edge_registry.rs` | Holds the shared `EdgeProxy` and lists the edges, so the order builder and the link reach the same proxy (T023). |
| `crates/micold-daemon/src/orchestrator/link.rs` | The edge's link attaches to the proxy and feeds it the edge's `EdgeMcp` frames; the link's end fails pending calls offline (T023, `PendingCall` failure on link loss). |
| `crates/micold-daemon/src/orchestrator/ws.rs` | Routes `/v1/edge-mcp/<n>/<s>` to the proxy on the orchestrator's API listener (T023's endpoint). |
| `crates/micold-daemon/src/orchestrator_link/dial.rs`, `crates/micold-daemon/src/orchestrator_link/mod.rs` | The edge side of the link: the dialled link hands `EdgeMcp` frames to the edge's frame handler and sends its replies (T022, frame serving). |
| `crates/micold-daemon/tests/edge_mcp/rig.rs`, `crates/micold-daemon/tests/link_cert/support.rs`, `crates/micold-daemon/tests/edge_enroll.rs` | Test rig for T020/T021 (real link, fake MCP server); `edge_announcement` moved from `edge_enroll.rs` into the shared link test support so the new tests reuse it. |
| `crates/micold-e2e/tests/edge/online.rs` | `edge_target`, `edge_status` and `wait_for_phase` made `pub(crate)` for `edge/mcp.rs` (T025). |
| `deploy/helm/micold-edge/templates/configmap.yaml` | `mcp.callTimeoutSeconds` (default 60, capped at 70 under the orchestrator's call deadline) passed to the edge as `MICOLD_EDGE_CALL_TIMEOUT_SECONDS` (T022): the environment entry. |
| `deploy/helm/micold-edge/values.yaml` | `mcp.callTimeoutSeconds` (default 60, capped at 70 under the orchestrator's call deadline) passed to the edge as `MICOLD_EDGE_CALL_TIMEOUT_SECONDS` (T022): the default. |
| `deploy/helm/micold-edge/values.schema.json` | `mcp.callTimeoutSeconds` (default 60, capped at 70 under the orchestrator's call deadline) passed to the edge as `MICOLD_EDGE_CALL_TIMEOUT_SECONDS` (T022): the bounds. |

`mcp_relay.rs` (MISSING, T024; `crates/micold-daemon/src/mcp_relay.rs`): not edited. The relay (#2175) already holds any `UpstreamGrant` of a work order for its task and drops it at task end, with no edge-specific code: an edge grant is an ordinary `UpstreamGrant` whose URL is the orchestrator's `/v1/edge-mcp/<edge>/<server>` and whose name is `edge-<name>-<server>`. T024's work therefore landed in the order builder (`directory.rs`) and the task book's end hook; `tests/edge_relay.rs` (T021) drives the unchanged relay against the proxy and checks the grant, the relay name and the tool prefix.
