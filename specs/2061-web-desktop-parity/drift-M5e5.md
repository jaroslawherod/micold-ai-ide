# Plan drift, M5e5

- `apps/client/src/features/session/errors.ts`, `apps/client/src/i18n/{en,pl}.json`, `apps/client/tests/i18n/refusal-reasons.test.ts`: T125's client refusal texts (review A r2 F3).
- `crates/micold-core/src/client_api/{classify.rs,messages.rs}`: T125.
- `crates/micold-daemon/tests/orchestrator/ws_github.rs`: the `set_reviewed` signature change; `tests/orchestrator/main.rs` registers the tests.
- `packages/protocol/{src/api.ts,src/mock/*,src/real/RealOrchestratorApi.ts,tests/*}`: T127.
- `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts`: regenerated schema and types.
- `MISSING contracts/review-ws.md` is a false positive: T127 names it without the `specs/` prefix.
