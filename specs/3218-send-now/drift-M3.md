# Files of milestone M3 that its tasks do not name

Checked with `scripts/autopilot/plan-drift.sh specs/3218-send-now M3`.

The check does not know `.ts` and `.tsx` and does not expand `{…}` paths, so it reports files the tasks name: the
protocol core files of T032, the client and `packages/protocol` files of T036, `queue.ts` and `queue.test.ts` of
T037, `send-now.spec.ts` and `screens.ts` of T038, and `server.rs` of T034.

- `crates/micold-daemon/src/sessions/structured.rs` (T034) did not change: `unwritten.up_to` already covers a
  later written turn, so `write_interrupt` needed no change.
- `contracts/ui.md` is followed, not edited.
- T036 also names `TranscriptView.test.tsx`, which did not change: `QueueCard.test.tsx` renders the whole
  `TranscriptView`, so the view's cases are there.

| File | Why it changed |
|---|---|
| `apps/client/src/features/sessions/transcript/QueueRow.tsx` | the row of `QueueCard.tsx` holds the menu item |
| `apps/client/tests/support/turnQueue.tsx` | the scripted service knows `interruptAndSend` |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | the `turn_ended` refusal has a text |
| `crates/micold-core/tests/structured_wire.rs` | the new field of `StructuredInput` |
| `crates/micold-daemon/tests/support/structured.rs` | the fake CLI does the race of T034 |
| `crates/micold-orchestrator/src/sessions/transcript.rs` | builds `StructuredInput`, so it takes the new field |
| `crates/micold-orchestrator/tests/orchestrator/{ws_support,ws_turn_queue}.rs` | the older daemon of the tests also drops `send-now/2` |
| `crates/micold-orchestrator/tests/orchestrator/board_sessions.rs` | the request wakes a held session (review A) |
| `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` | generated |
| `packages/protocol/tests/api.test.ts` | the list of the API's calls |
| `apps/client/e2e/send-now.spec.ts`, `apps/client/e2e/visual/screens.ts`, `apps/client/src/features/sessions/transcript/HandedOver.tsx`, `apps/client/src/features/sessions/transcript/QueueCard.tsx`, `apps/client/src/features/sessions/transcript/TranscriptView.tsx`, `apps/client/src/features/sessions/transcript/queue.ts`, `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`, `apps/client/src/platform/api/errors.ts`, `apps/client/tests/features/sessions/transcript/QueueCard.test.tsx`, `apps/client/tests/features/sessions/transcript/queue.test.ts`, `crates/micold-core/src/platform/client_api/classify.rs`, `crates/micold-core/src/platform/client_api/messages.rs`, `crates/micold-core/src/platform/client_api/session_input.rs`, `crates/micold-core/src/platform/protocol/messages.rs`, `crates/micold-core/src/platform/protocol/version.rs`, `crates/micold-daemon/src/platform/server.rs`, `crates/micold-orchestrator/tests/orchestrator/ws_support.rs`, `crates/micold-orchestrator/tests/orchestrator/ws_turn_queue.rs`, `packages/protocol/src/api.ts`, `packages/protocol/src/mock/index.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/tests/queue.test.ts` | named by T032, T034 and T036 to T038 in a short form; written out for the check |
