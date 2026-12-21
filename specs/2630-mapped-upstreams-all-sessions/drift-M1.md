# Plan drift, M1

| Path | Reason |
|---|---|
| `packages/protocol/src/api.ts` | T011's "orchestrator API module": the client's orchestrator API interface lives in `packages/protocol`, not `apps/client/src/api`; adds `restartSession`. |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | T011: the real implementation of `restartSession` (sends `restart_session`). |
| `packages/protocol/src/mock/index.ts` | T011: the mock API gets a no-op `restartSession` so the mock build and its E2E compile. |
| `packages/protocol/tests/api.test.ts` | T011: the fake API in the protocol tests gets `restartSession`. |
| `packages/protocol/src/generated/client-api.ts` | T007: output of `mise run api-types` for `RequestBody::RestartSession`. |
| `packages/protocol/schema/client-api.schema.json` | T007: output of `mise run api-types` for `RequestBody::RestartSession`. |
| `apps/client/src/features/session/SessionContent.tsx` | T011 names it; listed because the drift script's extension list omits `.tsx`. |
| `apps/client/tests/session/SessionContent.test.tsx` | T010 names it; listed because the drift script's extension list omits `.tsx`. |
| `apps/client/e2e/session-restart-refresh.spec.ts` | T012: the Playwright spec lives where the client's E2E suite runs (`apps/client/e2e/`); `e2e/ui/` is a placeholder nothing runs. T012's path is corrected in tasks.md. |
| `crates/micold-e2e/tests/tokens/main.rs` | T012: registers the new `restart_refresh` test module. |
| `deploy/e2e/fake-github.yaml` | T012 red-CI fix (ledger D10): seeds `olden/refresh` as a public repo so the kind tokens suite's `restart_refresh` clone succeeds. |

`MISSING contracts/client-api.md` is a false positive: the contract was amended under `specs/` (D8).
`ws.rs` calls `project_upstreams_changed` instead of T003's `project_changed`: ledger D9.
