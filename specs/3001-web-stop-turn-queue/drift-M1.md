# M1 plan drift (#3001)

Recorded reasons for `scripts/autopilot/plan-drift.sh`. The script reads no `.ts`/`.tsx` path and no brace list
(`{a,b}.rs`), so most files below are named by their task and still listed.

## Named by a task in a form the script does not read

- `.specify/feature.json`
- `apps/client/e2e/desk.spec.ts`
- `apps/client/e2e/geometry.spec.ts`
- `apps/client/e2e/turn-queue.spec.ts`
- `apps/client/src/features/coordination/desk/DeskChat.tsx`
- `apps/client/src/features/sessions/SessionContent.tsx`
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
- `apps/client/src/ui/AppCard.tsx`
- `apps/client/src/ui/AppTextField.tsx`
- `apps/client/tests/features/sessions/transcript/PermissionCard.test.tsx`
- `apps/client/tests/features/sessions/transcript/QueueCard.test.tsx`
- `apps/client/tests/features/sessions/transcript/TurnStrip.test.tsx`
- `apps/client/tests/features/sessions/transcript/inputState.test.ts`
- `apps/client/tests/features/sessions/transcript/queue.test.ts`
- `apps/client/tests/features/sessions/transcript/stream.test.ts`
- `apps/client/tests/i18n/refusal-reasons.test.ts`
- `apps/client/tests/support/turnQueue.tsx`
- `crates/micold-core/src/platform/client_api/attach.rs`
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
- `packages/protocol/tests/api.test.ts`
- `packages/protocol/tests/mockTurnQueue.test.ts`
- `packages/protocol/tests/real/transcript.test.ts`

- `apps/client/e2e/visual/screens.ts`

## Other

- `.specify/feature.json`: written by the spec unit to point at this feature.
- `contracts/ui.md`, `data-model.md`, `quickstart.md`: the tasks cite them; they are spec documents, not code to change.
- `scripts/dev/api-types.sh`: T009 runs it; it is not changed.
- `docs/user-guide/orchestrator-mode.md`, `docs/user-guide/web-client.md`: changed by T023, T033, T039 and T045.
