# Plan drift, M1

Paths the M1 task lines name only by directory or by a short name, or that a task needs without
naming. Each is part of the task named beside it.

- `apps/client/src/components/ConfirmDialog.tsx`, `apps/client/tests/components/ConfirmDialog.test.tsx`: T001, T002 (named by name only).
- `apps/client/src/features/settings/Users.tsx`, `apps/client/tests/settings/Users.test.tsx`: T010, T011 (named by name only).
- `apps/client/src/features/settings/useUsers.ts`: T011, the read of the list shared by the section and the owner-only entry.
- `apps/client/src/features/settings/SettingsPage.tsx`, `apps/client/tests/settings/SettingsPage.test.tsx`: T011, section `users` and owner-only filtering.
- `apps/client/src/features/session/errors.ts`, `apps/client/tests/i18n/refusal-reasons.test.ts`: T011, refusal keys (`errorKeyOf`) and the parity test that lists them.
- `crates/micold-daemon/tests/orchestrator/store_suite.rs`: T003/T004, the store suite case that runs against both SQL stores.
- `packages/protocol/src/api.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/index.ts`: T009, named by name only.
- `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts`: T009, the output of `mise run api-types`.
- `packages/protocol/tests/api.test.ts`, `tests/mockContract.test.ts`, `tests/real/users.test.ts`: T008, protocol jest.
- `apps/client/e2e/settings-layout.spec.ts`: T011, a CI fix. The owner mock gains a seventh index entry (Users, FR-011), so the Tab-order e2e waits for it and expects it.

No `tdd/` directory: this feature's tasks were driven test-first by the tasks' order (tests T001, T003, T006, T008, T010 before their code); no cycle-log is kept.

Full paths: `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts` (T009); `packages/protocol/tests/mockContract.test.ts`, `packages/protocol/tests/real/users.test.ts` (T008).
