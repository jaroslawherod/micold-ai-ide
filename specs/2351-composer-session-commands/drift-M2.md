# Plan drift, M2

`scripts/autopilot/plan-drift.sh` extracts planned paths by extension and its list has no `ts` or
`tsx`, so it reports every TypeScript file of M2 as `UNPLANNED`. Each is named by an M2 task:

- `packages/protocol/tests/real/transcript.test.ts`: T017.
- `packages/protocol/tests/mock.test.ts`: T018.
- `apps/client/tests/transcript/commands.test.ts`: T019.
- `apps/client/tests/transcript/stream.test.ts`: T020.
- `apps/client/tests/transcript/commandPalette.test.tsx`: T021.
- `apps/client/e2e/composer.spec.ts`: T022, T023, T036.
- `apps/client/e2e/stack/structured.spec.ts`: T024.
- `packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`: T025.
- `packages/protocol/src/mock/fixture.ts`, `packages/protocol/src/mock/index.ts`: T026.
- `apps/client/src/features/transcript/stream.ts`: T027.
- `apps/client/src/features/transcript/commands.ts`: T028.
- `apps/client/src/components/PickerRow.tsx`, `apps/client/src/components/keepVisible.ts`: T029.
- `apps/client/src/features/transcript/CommandPalette.tsx`: T031.
- `apps/client/src/features/transcript/Composer.tsx`, `apps/client/src/features/transcript/TranscriptView.tsx`: T032.
- `packages/protocol/src/generated/client-api.ts`: named by T025 as the source of `SessionCommand`; read, not changed (M1 generated it).
