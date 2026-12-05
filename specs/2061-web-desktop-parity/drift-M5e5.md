# Plan drift, M5e5

- `apps/client/src/features/session/errors.ts`, `apps/client/src/i18n/{en,pl}.json`, `apps/client/tests/i18n/refusal-reasons.test.ts`: T125's client refusal texts (review A r2 F3).
- `crates/micold-core/src/client_api/{classify.rs,messages.rs}`: T125.
- `crates/micold-daemon/tests/orchestrator/ws_github.rs`: the `set_reviewed` signature change; `tests/orchestrator/main.rs` registers the tests.
- `packages/protocol/{src/api.ts,src/mock/*,src/real/RealOrchestratorApi.ts,tests/*}`: T127.
- `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts`: regenerated schema and types.
- `MISSING contracts/review-ws.md` is a false positive: T127 names it without the `specs/` prefix.

## Recorded at close-out

`plan-drift.sh M5e5 907086d^ 907086d` (PR #2118) found these paths unrecorded. The PR was reviewed and merged; each path served the milestone's own tasks, so none is unbuilt or unplanned behaviour.

| Path | Drift | Reason |
|---|---|---|
| `apps/client/src/i18n/en.json` | unplanned | the milestone's UI strings, en and pl (i18n is required) |
| `apps/client/src/i18n/pl.json` | unplanned | the milestone's UI strings, en and pl (i18n is required) |
| `crates/micold-core/src/client_api/classify.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/src/client_api/messages.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-daemon/tests/orchestrator/main.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `packages/protocol/src/api.ts` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `packages/protocol/src/mock/fixture.ts` | unplanned | mock and real `OrchestratorApi` for the milestone's client API |
| `packages/protocol/src/mock/index.ts` | unplanned | mock and real `OrchestratorApi` for the milestone's client API |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | unplanned | mock and real `OrchestratorApi` for the milestone's client API |
| `packages/protocol/tests/api.test.ts` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `packages/protocol/tests/mockProjects.test.ts` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `packages/protocol/tests/real/review.test.ts` | unplanned | test of the milestone's behaviour, or a test harness it needed |
