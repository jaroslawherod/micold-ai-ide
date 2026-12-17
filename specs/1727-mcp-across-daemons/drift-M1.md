# Plan drift, M1

Paths changed that no M1 task names, and why:

- `crates/micold-core/src/mcp/errors.rs`: `Deserialize` on the error category, for `PeerError` on the wire.
- `crates/micold-core/tests/{protocol_roundtrip,schema_hash}.rs`: the new messages' round trip and the schema-hash bump.
- `crates/micold-daemon/src/{e2e_link,mcp/confirm,orchestrator/watch}.rs`, `tests/orchestrator/support.rs`: struct-literal fixes for the new `target_daemon` field and rig changes.
- `crates/micold-daemon/src/server.rs`: the `PeerServe` arm of the client-message dispatch (T012's "hook into the dispatch").
- `crates/micold-daemon/src/orchestrator/mod.rs`, `orchestrator_link/dial.rs`: module wiring and the gateway install on link up (T014).
- `tests/mcp_peer/{hidden,input,lifecycle,worktrees}.rs`: empty modules T002 creates for later milestones.

Planned paths not touched: `hub.rs`, `tests/orchestrator_route/main.rs` and `tests/support/linked_daemon.rs` were reuse names; the rig reuses `tests/support/linked_daemon.rs` and the relay needs no hub change.

T009 coverage: relay candidates by identity and tenant (registry unit test), the caller's own daemon left out, an offline daemon named in `unreachable` and another project not reached (`reads.rs`). A needs-update daemon and a timeout reason are not yet covered by an integration test; they are covered as reason text in core.
- docs/user-guide/sandboxed-daemon.md: link repointed at the renamed agent-tools heading (T018).

Full paths, as the plan-drift script matches them (reasons are in the list above):

- crates/micold-core/tests/protocol_roundtrip.rs
- crates/micold-core/tests/schema_hash.rs
- crates/micold-daemon/src/e2e_link.rs
- crates/micold-daemon/src/mcp/confirm.rs
- crates/micold-daemon/src/orchestrator/watch.rs
- crates/micold-daemon/src/orchestrator_link/dial.rs
- crates/micold-daemon/tests/mcp_peer/hidden.rs
- crates/micold-daemon/tests/mcp_peer/input.rs
- crates/micold-daemon/tests/mcp_peer/lifecycle.rs
- crates/micold-daemon/tests/mcp_peer/worktrees.rs
- crates/micold-daemon/tests/orchestrator/support.rs
- packages/protocol/src/mock/index.ts: `MOCK_PROTOCOL_VERSION` tracks `PROTOCOL_VERSION` 116 (the mock daemon list reports it).
- drift-M1.md: this file; T009 names it as the place for the uncovered cases, it is not a code path.
