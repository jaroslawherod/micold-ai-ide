# Plan drift, M5b

- `crates/micold-core/src/protocol/version.rs`, `schema_hash.rs`: PROTOCOL_VERSION 110 to 111 (`ClientMsg::SessionDismissLostToOom`, `SessionSummary.lost_to_oom`, `WireLifecycle::WaitingForMemory`).
- `crates/micold-core/src/client_api/messages.rs`: client API `RequestBody::DismissLostToOom`; `Session.lost_to_oom` and `Session.waiting_for_memory`; `directory.rs` gains `dismiss_oom` (send plus ping).
- `apps/client/src/features/sidebar/tree.ts`: `SessionTreeRow.daemon`, so the row can address its daemon for the dismiss call.
- `packages/protocol/src/mock/index.ts`: mock control `setSessionMemoryState`.
- `apps/client/tests/sidebar/lostToOom.test.tsx`: T035 (client tests live under `apps/client/tests/`).
- `docs/user-guide/web-client.md`: T036b, a subsection after "The memory warning".
- Playwright visual pass: left to CI.
- `apps/client/src/components/LocationRow.tsx`: the session row lives here, not in `features/sidebar/` (T036a); it gains the marker, the dismiss `IconAction` and the badge.
- `apps/client/src/i18n/en.json`, `pl.json`: the three message keys in both locales.
- `crates/micold-daemon/src/catalog.rs`, `state.rs`, `server.rs`, `mcp/tools.rs`, `orchestrator/ws.rs`, `orchestrator/watch.rs`: the dismiss path from the wire message to the catalog, and `WaitingForMemory` in the lifecycle mappings (T036).
- `crates/micold-core/src/client_api/classify.rs`, `diff.rs`, `protocol/messages.rs`, `attention.rs`: the new request is classified Write, the new fields enter the snapshot diff, and the new wire variant is matched exhaustively.
- `crates/micold-core/tests/client_api_vectors.rs`, `protocol_roundtrip.rs`: vectors and round trip for the new fields and message.
- `packages/protocol/src/api.ts`, `types.ts`, `wire.ts`, `real/RealOrchestratorApi.ts`, `schema/client-api.schema.json`, `tests/api.test.ts`: the client API method, types, mapping, regenerated schema and the stub orchestrator in the API test.
- No `tdd/cycle-log.md`: this feature does not keep one; test-first order is in the commit history.
