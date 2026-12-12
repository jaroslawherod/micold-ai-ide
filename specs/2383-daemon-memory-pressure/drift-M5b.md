# Plan drift, M5b

- `crates/micold-core/src/protocol/version.rs`, `schema_hash.rs`: PROTOCOL_VERSION 110 to 111 (`ClientMsg::SessionDismissLostToOom`, `SessionSummary.lost_to_oom`, `WireLifecycle::WaitingForMemory`).
- `crates/micold-core/src/client_api/messages.rs`: client API `RequestBody::DismissLostToOom`; `Session.lost_to_oom` and `Session.waiting_for_memory`; `directory.rs` gains `dismiss_oom` (send plus ping).
- `apps/client/src/features/sidebar/tree.ts`: `SessionTreeRow.daemon`, so the row can address its daemon for the dismiss call.
- `packages/protocol/src/mock/index.ts`: mock control `setSessionMemoryState`.
- `apps/client/tests/sidebar/lostToOom.test.tsx`: T035 (client tests live under `apps/client/tests/`).
- `docs/user-guide/web-client.md`: T036b, a subsection after "The memory warning".
- Playwright visual pass: left to CI.
