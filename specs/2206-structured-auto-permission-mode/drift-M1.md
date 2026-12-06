# Plan drift, M1 (#2206)

Paths the diff touches that no M1 task line names, and planned paths it does not touch.

## UNPLANNED (touched, for a reason)

| Path | Reason |
|---|---|
| `crates/micold-core/src/attention.rs`, `crates/micold-core/src/client_api/diff.rs`, `crates/micold-core/tests/client_api_vectors.rs` | struct literals of `SessionSummary` / client `Session` gain the new fields (compile fix, no behaviour) |
| `crates/micold-core/tests/session_store.rs` | the store round-trip tests of T002 live here (`StoredSession` is private to `store.rs`; its tests are the integration tests of this file) |
| `crates/micold-core/tests/fixtures/permission-prompt/README.md` | records the new `launched-auto` run of the `mode-change` fixture (T005) |
| `crates/micold-daemon/tests/orchestrator/ws_structured.rs`, `ws_support.rs` | T012's orchestrator tests (names contain `permission`); `ws_support.rs` drops the new capability from the older-daemon announcement |
| `crates/micold-daemon/tests/structured_permission.rs` | T008's "Auto session whose CLI hands a request to the prompt tool" case needs this file's prompt-tool harness |
| `packages/protocol/src/{api,types,wire}.ts`, `mock/index.ts`, `real/RealOrchestratorApi.ts`, `generated/client-api.ts`, `tests/api.test.ts`, `tests/permissionMode.test.ts` | T014/T015 name these as `{api.ts,types.ts,wire.ts,mock/index.ts,real/RealOrchestratorApi.ts}` and the generated file by directory; `api.test.ts` carries the `OrchestratorApi` stub that gains the new method |
| `scripts/tests/local-stack-session-probe.test.sh` | T016: a shell test of the argv-recording stand-in against a fake real claude |

## MISSING (planned, not touched)

| Path | Reason |
|---|---|
| `crates/micold-core/tests/client_api_schema.rs` | unchanged: it compares the checked-in schema with the generated one and passes once `scripts/api-types.sh` regenerated the schema |
| `scripts/api-types.sh` | run, not edited |
| `crates/micold-daemon/tests/structured_session.rs` | T008's cases fit `structured_permission_mode.rs`, `structured_permission.rs` and `structured_switch.rs`; the suite still runs in the Verify step |
| `contracts/e2e.md` | not edited; `contracts/wire.md` was corrected (no `skip_serializing_if` on `SessionSummary.auto_unavailable`: postcard is not self-describing) |
