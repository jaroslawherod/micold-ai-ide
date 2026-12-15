# Plan drift, M3

| Path | Reason |
|---|---|
| `packages/protocol/src/api.ts` | The TS `PendingConfirmation` gains `retained` (T033 sets it in the mock, which needs the type). |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | Maps `retained` from the wire (`c.retained ?? false`). |
| `packages/protocol/src/mock/index.ts`, `packages/protocol/src/generated/client-api.ts`, `apps/client/src/features/session/ConfirmationHost.tsx`, `apps/client/tests/session/ConfirmationHost.test.tsx` | Named by T029, T033, T034 as directories or globs. |

Protocol version: main was already at 111, so the bump is 111 -> 112 (the plan said 109 -> 110).
`MISSING crates/micold-daemon/src/state.rs`: the registry in `confirm.rs` builds the prompt, so T031 needed no change there. `MISSING scripts/*` and `contracts/protocol-delta.md` are read-only references.

Recorded at close: `packages/protocol/tests/real/confirmations.test.ts` is UNPLANNED: CI went red after the main merge because its expectation lacked `retained: false`; the fix is test-only (see the ledger's *Follow-ups not done* section (it holds the M3 red-fix line)). `scripts/api-types.sh` and `scripts/build-lock.sh` are MISSING: commands the tasks run, not files they change.
