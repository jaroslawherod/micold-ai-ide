# Plan drift, M2

Paths the M2 task lines name only by directory or by a short name, or that a task needs without
naming. Each is part of the task named beside it.

- `crates/micold-core/src/orchestrator/auth.rs`: T013/T014, `AuthStore::invites` and its in-memory implementation and test.
- `crates/micold-daemon/src/orchestrator/db/auth.rs`, `crates/micold-daemon/tests/orchestrator/store_suite.rs`: T014/T013, the SQL implementation and the store suite case that runs against both stores.
- `crates/micold-core/src/client_api/messages.rs`, `crates/micold-core/src/client_api/classify.rs`: T014, `ListInvites`, `Invites`, `InviteRow`, and the owner-only class.
- `crates/micold-daemon/src/orchestrator/user_ops.rs`, `crates/micold-daemon/src/orchestrator/ws.rs`: T016, the handler.
- `crates/micold-daemon/tests/orchestrator/ws_admin.rs`: T015.
- `packages/protocol/src/api.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/index.ts`: T018, named by name only.
- `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts`: T018, the output of `mise run api-types`.
- `packages/protocol/tests/api.test.ts`, `tests/mockContract.test.ts`, `tests/real/users.test.ts`: T017, protocol jest.
- `apps/client/src/features/settings/Invites.tsx`, `apps/client/tests/settings/Invites.test.tsx`: T019, T020.
- `apps/client/src/features/settings/SettingsPage.tsx`: T020, `Invites` renders under `Users` in the `users` section, so no new index entry (the Tab-order e2e `settings-layout.spec.ts` and `pseudo.spec.ts` need no change: the mock owner lists no invite, so no sentence-like data shows).
- `apps/client/src/features/session/errors.ts`, `apps/client/tests/i18n/refusal-reasons.test.ts`: T020, refusal keys `invalid_ttl`, `invalid_email` and the parity test that lists them.
- `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`: T020, i18n.

No `tdd/` directory, as for M1.
