# Plan drift, M5g1

- Review A F1: the relay conversation sends `Hello` with `client_build` `orchestrator-view` (`VIEW_RELAY_BUILD`); the daemon counts its `WindowView` as a window in view but keeps it out of `focus_order` and out of the Session error notice and reveal targets (`Views::set_relay_view`). This is a small daemon change the design (plan.md *M5g design*, "no daemon change") did not foresee; no wire change, no protocol bump.

## Unplanned paths

- `plan-drift.sh` does not match `ts`/`tsx`, `json` or `md`, so these are recorded here. All are named by T148-T150 in tasks.md.
- `apps/client/src/features/attention/useViewReport.ts`, `apps/client/src/features/session/SessionContent.tsx`, `apps/client/src/platform/focus.ts`, `apps/client/tests/attention/viewReport.test.tsx` (T150).
- `apps/client/e2e/stack/structured.spec.ts`: US3-3 now leaves the window unfocused before the ask, since a focused web window reports the session in view and the fake CLI asks before the withdrawal sent on leaving lands (review r1 CI race).
- `crates/micold-daemon/src/orchestrator/mod.rs` (declares `view`) and `crates/micold-daemon/tests/orchestrator/main.rs` (declares `ws_view`) (T148).
- `crates/micold-daemon/src/orchestrator/list.rs`, `crates/micold-daemon/src/attention.rs`, `crates/micold-daemon/src/state.rs`, `crates/micold-core/src/protocol/messages.rs` (review A F1, above).
- `docs/user-guide/web-client.md`, `specs/2061-web-desktop-parity/contracts/structured-ws.md` (T150).
- `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` (regenerated, T148); `packages/protocol/src/api.ts`, `packages/protocol/src/mock/index.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/real/transcript.test.ts` (T149).
- `contracts/structured-ws.md` (T150) is under `specs/`, which `plan-drift.sh` does not compare: it is changed (*Report what is in view*).
