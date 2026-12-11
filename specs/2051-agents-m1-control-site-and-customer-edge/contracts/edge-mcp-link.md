# Contract: edge link and MCP proxy

- **Announcement**: `LinkAnnouncement` with `id = <EdgeName>`, capabilities `{edge-mcp}`; certificate identity must equal `id` (existing `check_link_certificate`). The orchestrator refuses it unless an `Edge` of that name exists (`CertificateNotEnrolled`) and no live link of that name exists (`DuplicateName`).
- **Frames** (`McpFrame`, after `Welcome`): `Request{call_id, server, json-rpc}` orchestrator to edge; `Response{call_id, json-rpc}` or `Error{call_id, code, message}` back; `Cancel{call_id}`. `call_id` is unique per link; responses are matched by id, never by order. Max frame 4 MiB; larger is `Error{TooLarge}`.
- **Session view**: the session's MCP server list contains `edge/<name>/<server>` per `Edge.spec.servers`; `tools/list` and `tools/call` are forwarded; the tool names the CLI sees are prefixed by the CLI's own `mcp__edge_<name>_<server>__`.
- **Errors**: link down or absent -> JSON-RPC error code `-32001`, message `edge "<name>" is offline`; calls pending when the link drops fail the same way within 1 s; no retry inside the proxy. After the link returns, the next call works with no session restart.
- **Edge side**: forwards to `127.0.0.1:<port>` of the pod's MCP servers over HTTP (streamable-http), one HTTP client per server, per-call timeout 60 s (value `mcp.callTimeoutSeconds`).
