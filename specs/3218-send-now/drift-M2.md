# Files of milestone M2 that its tasks do not name

Checked with `scripts/autopilot/plan-drift.sh specs/3218-send-now M2`.

The check does not know `.ts` and `.tsx`, so it reports every client file. These are named by the tasks:
`packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`,
`packages/protocol/tests/queue.test.ts` (T022); `apps/client/src/ui/OverflowMenu.tsx`, `apps/client/src/ui/AppMenu.tsx`,
`apps/client/tests/ui/kit.test.tsx` (T023); `apps/client/src/features/sessions/transcript/queue.ts`,
`apps/client/src/platform/api/errors.ts`, `apps/client/tests/features/sessions/transcript/queue.test.ts` (T024);
`apps/client/src/features/sessions/transcript/QueueCard.tsx`, `apps/client/src/features/sessions/transcript/HandedOver.tsx`,
`apps/client/src/features/sessions/transcript/TranscriptView.tsx`,
`apps/client/tests/features/sessions/transcript/QueueCard.test.tsx`, `apps/client/src/i18n/en.json`,
`apps/client/src/i18n/pl.json` (T025 to T028); `apps/client/e2e/send-now.spec.ts`, `apps/client/e2e/geometry.spec.ts`,
`apps/client/e2e/desk.spec.ts`, `apps/client/e2e/visual/screens.ts` (T029); `apps/client/playwright.real.config.ts` (T030).
T025 also names `TranscriptView.test.tsx`, which did not change: `QueueCard.test.tsx` renders the whole `TranscriptView`
(`tests/support/turnQueue.tsx`), so its cases of the view, as the command that runs, are there.
`contracts/ui.md` is in this directory, which the check does not compare.

| File | Why it changed |
|---|---|
| `apps/client/src/features/sessions/transcript/QueueRow.tsx` | the row of `QueueCard.tsx`, on its own since it has more controls and a narrow form |
| `apps/client/tests/support/turnQueue.tsx` | the scripted service of the queue's tests knows `sendNow` and `handed` |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | the new refusal reasons of T024 have a text |
| `apps/client/e2e/helpers.ts`, `apps/client/e2e/turn-queue.spec.ts`, `apps/client/e2e/desk-bottom.spec.ts` | the stories of #3001 reach edit, take back and remove through the narrow card's menu |
| `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/real/transcript.test.ts` | the list of the API's calls, and an input with `handed` |
| `crates/micold-orchestrator/tests/orchestrator/main.rs` | the module of T030 |
| `crates/micold-orchestrator/tests/orchestrator/ws_support.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`, `crates/micold-orchestrator/tests/hold_and_first/auto_fix_e2e.rs` | T030 starts the browser as these two do: the start is one helper now |
| `crates/micold-orchestrator/tests/orchestrator/ws_send_now.rs` | T030 uses two of its helpers |
| `mise.toml`, `docs/development/client.md` | `client-e2e-real` names the new test |
| `crates/micold-daemon/src/platform/state.rs` | D11: `input_reported` is private to the crate and names its locks (a review finding of M1) |
