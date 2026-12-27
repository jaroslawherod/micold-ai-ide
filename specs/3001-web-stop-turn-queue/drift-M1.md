# M1 plan drift (#3001)

Recorded reasons for `scripts/autopilot/plan-drift.sh`. The script reads no `.ts`/`.tsx` path and no brace list
(`{a,b}.rs`), so most files below are named by their task and still listed.

## Named by a task in a form the script does not read

- `apps/client/e2e/geometry.spec.ts`
- `apps/client/e2e/turn-queue.spec.ts`
- `apps/client/src/features/sessions/transcript/Composer.tsx`
- `apps/client/src/features/sessions/transcript/FullInputDialog.tsx`
- `apps/client/src/features/sessions/transcript/PermissionCard.tsx`
- `apps/client/src/features/sessions/transcript/PictureChips.tsx`
- `apps/client/src/features/sessions/transcript/QueueCard.tsx`
- `apps/client/src/features/sessions/transcript/QueuedEdit.tsx`
- `apps/client/src/features/sessions/transcript/TranscriptView.tsx`
- `apps/client/src/features/sessions/transcript/TurnStrip.tsx`
- `apps/client/src/features/sessions/transcript/composerDraft.ts`
- `apps/client/src/features/sessions/transcript/queue.ts`
- `apps/client/src/features/sessions/transcript/stream.ts`
- `apps/client/src/i18n/en.json`
- `apps/client/src/i18n/pl.json`
- `apps/client/src/platform/api/errors.ts`
- `apps/client/src/theme/layout.ts`
- `apps/client/src/ui/AppTextField.tsx`
- `apps/client/tests/features/sessions/transcript/PermissionCard.test.tsx`
- `apps/client/tests/features/sessions/transcript/QueueCard.test.tsx`
- `apps/client/tests/features/sessions/transcript/TurnStrip.test.tsx`
- `apps/client/tests/features/sessions/transcript/inputState.test.ts`
- `apps/client/tests/features/sessions/transcript/queue.test.ts`
- `apps/client/tests/features/sessions/transcript/stream.test.ts`
- `crates/micold-core/src/platform/client_api/messages.rs`
- `crates/micold-core/src/platform/client_api/mod.rs`
- `crates/micold-core/src/platform/protocol/version.rs`
- `crates/micold-core/tests/schema_hash.rs`
- `crates/micold-daemon/src/platform/state.rs`
- `crates/micold-daemon/tests/support/structured.rs`
- `packages/protocol/schema/client-api.schema.json`
- `packages/protocol/src/api.ts`
- `packages/protocol/src/generated/client-api.ts`
- `packages/protocol/src/mock/index.ts`
- `packages/protocol/src/real/RealOrchestratorApi.ts`
- `packages/protocol/tests/real/transcript.test.ts`
- `apps/client/e2e/visual/screens.ts`

## Changed, not planned

- `apps/client/src/ui/AppCard.tsx`: a `shrink` prop. The queue's list has to scroll inside its card when the column is short
  (contracts/ui.md *Height*); the card had no way to give way.
- `apps/client/src/features/coordination/desk/DeskChat.tsx`: on a phone's desk the chat asks the waiting item above for the height a
  turn and a queue need. The plan kept the chat at 304 px, which hid the prompt.
- `apps/client/src/features/sessions/SessionContent.tsx`: hands that wish for height from the transcript view to the desk, and tells
  the view that a session is a coordinator's own (FR-005).
- `apps/client/e2e/desk.spec.ts`: the desk cases of contracts/ui.md *Height*. T027 named `geometry.spec.ts`, but the desk's set-up
  helpers are here.
- `crates/micold-core/src/platform/client_api/attach.rs`: `prompt_image`, the way back of the picture conversion that is already in
  this file, for the answer of `take_queued`.
- `apps/client/tests/support/turnQueue.tsx`: the scripted view that `QueueCard`, `TurnStrip` and `PermissionCard` tests share.
- `packages/protocol/tests/mockTurnQueue.test.ts`: the browser cases rest on the mock's queue, so its behaviour has its own tests.
- `packages/protocol/tests/api.test.ts`: its complete fake of the API must have the seven new methods to compile.
- `apps/client/tests/i18n/refusal-reasons.test.ts`: it lists every refusal reason and fails without the new ones.
- `apps/client/src/features/sessions/transcript/opens.ts` (review A1): the count of opens, shared by the view and a take-back's answer
  that comes when no view is shown.
- `crates/micold-orchestrator/src/coordination/worker_loss.rs` (review A4): the refusal of `stop_session` for a coordinator's session,
  beside the other refusals by whose session it is.
- `crates/micold-orchestrator/tests/support/linked_daemon.rs` (review A2, A3): a daemon that links through a socket in front of the
  orchestrator, so that a test can cut or delay the answer to a take.

## Planned, not changed

- `packages/protocol/src/wire.ts` (T013, T021, T029, T037, T043): it converts snapshots and changes only. Transcript pushes and
  answers are read in `RealOrchestratorApi.ts`, which passes the generated types on, so there was nothing to convert.
- `packages/protocol/tests/real/RealOrchestratorApi.test.ts` (T017, T026, T035, T041): the cases of the seven requests are in
  `tests/real/transcript.test.ts`, which holds the other requests about one session and their helper.
- `apps/client/tests/features/sessions/transcript/TranscriptView.test.tsx` (T017, T026) and `Composer.test.tsx` (T026; no such file
  exists): `TurnStrip.test.tsx` and `QueueCard.test.tsx` render the whole `TranscriptView` with its composer, so the marker, the
  draft and the composer cases are there.

## Other

- `.specify/feature.json`: written by the spec unit to point at this feature.
- `contracts/ui.md`, `data-model.md`, `quickstart.md`: the tasks cite them; they are spec documents, not code to change.
- `scripts/dev/api-types.sh`: T009 runs it; it is not changed.
- `docs/user-guide/orchestrator-mode.md`, `docs/user-guide/web-client.md`: changed by T023, T033, T039 and T045.
