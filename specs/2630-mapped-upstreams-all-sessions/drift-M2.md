# Plan drift, M2

| Path | Reason |
|---|---|
| `crates/micold-core/src/attention.rs` | T017: a `SessionSummary` struct literal gets `binding_notice: None`. |
| `crates/micold-core/src/client_api/diff.rs` | T017: a client `Session` struct literal gets `binding_notice: None`. |
| `crates/micold-daemon/src/catalog.rs` | T017: a `SessionSummary` struct literal gets `binding_notice: None`. |
| `crates/micold-daemon/src/orchestrator/watch.rs` | T017: a client `Session` struct literal gets `binding_notice: None`. |
| `crates/micold-core/tests/protocol_roundtrip.rs` | T017: U4 round trip of `SessionSummary.binding_notice`, and the protocol version assertion 114 -> 115 (main took 114 for #1952 in the merge). |
| `crates/micold-core/tests/schema_hash.rs` | T017: the schema hash constant for protocol 115. |
| `crates/micold-core/tests/client_api_vectors.rs` | T017: client `Session` vectors get the defaulted `binding_notice` field. |
| `crates/micold-daemon/tests/mcp_binding_spawn.rs` | T015: the notice tests (U5-U7, a bound start clears the notice) live here, not in `state.rs` lib tests: the skip paths need the spawn sandbox. T015 is amended in tasks.md. |
| `crates/micold-daemon/tests/orchestrator/ws_upstreams.rs` | A16, the outer test for the relay-unavailable notice on the session row (cycle 15). |
| `packages/protocol/schema/client-api.schema.json` | T017: output of `mise run api-types` for `ClientBindingNotice` (D11). |
| `packages/protocol/src/generated/client-api.ts` | T017: output of `mise run api-types` for `ClientBindingNotice` (D11). |
| `packages/protocol/src/types.ts` | T020: the client `Session` type gets `bindingNotice`. |
| `packages/protocol/src/wire.ts` | T020: the wire mapping copies `binding_notice` to `bindingNotice`. |
| `packages/protocol/src/mock/index.ts` | T021: the mock has no relay, so its `restartSession` sets `relay_unavailable` for mapped upstreams; the e2e runs on the mock export. `MOCK_PROTOCOL_VERSION` 114 -> 115 with the wire bump. |
| `packages/protocol/tests/mockProjects.test.ts` | T021: pins the mock's notice behaviour. |
| `apps/client/src/features/session/SessionContent.tsx` | T020 names it; listed because the drift script's extension list omits `.tsx`. |
| `apps/client/tests/session/SessionContent.test.tsx` | T019 names it; listed because the drift script's extension list omits `.tsx`. |
| `apps/client/e2e/session-restart-refresh.spec.ts` | T021 names it; listed because the drift script's extension list omits `.ts` under `apps/client/e2e/`. |
