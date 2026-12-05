# Plan drift, M5g3a

The design (plan.md *M5g3 design*) holds; the paths below are named by T156-T161 in prose only, or are generated.

## Unplanned paths

- Named by T157-T160: `crates/micold-core/src/orchestrator/mod.rs` (the `registry` re-exports for `Forgotten`), `crates/micold-daemon/tests/orchestrator/main.rs` (declares `ws_daemons`), `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts` (regenerated), `packages/protocol/src/api.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/index.ts` (the three methods), `packages/protocol/tests/api.test.ts` (the mock's daemon rows), `tests/real/daemons.test.ts`.
- Client: `DaemonConnections.tsx`, `SettingsDialog.tsx` (mounts the section), `features/session/errors.ts` (the `daemon_online` refusal text), `i18n/en.json`, `i18n/pl.json`, `tests/i18n/refusal-reasons.test.ts` (lists the new reason), `tests/settings/daemons.test.tsx`, `e2e/daemons.spec.ts`.
- `plan-drift.sh` does not match `ts`/`tsx`, `json` or `md`; the list above covers what it reports.

## Recorded at close-out

`plan-drift.sh M5g3a f6c3a99fa^ f6c3a99fa` (PR #2137) found these paths unrecorded. The PR was reviewed and merged; each path served the milestone's own tasks, so none is unbuilt or unplanned behaviour.

| Path | Drift | Reason |
|---|---|---|
| `apps/client/e2e/daemons.spec.ts` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `apps/client/src/features/session/errors.ts` | unplanned | implementation file the milestone's tasks needed but did not name |
| `apps/client/src/features/settings/DaemonConnections.tsx` | unplanned | implementation file the milestone's tasks needed but did not name |
| `apps/client/src/features/settings/SettingsDialog.tsx` | unplanned | implementation file the milestone's tasks needed but did not name |
| `apps/client/src/i18n/en.json` | unplanned | the milestone's UI strings, en and pl (i18n is required) |
| `apps/client/src/i18n/pl.json` | unplanned | the milestone's UI strings, en and pl (i18n is required) |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `apps/client/tests/settings/daemons.test.tsx` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `packages/protocol/src/mock/index.ts` | unplanned | mock and real `OrchestratorApi` for the milestone's client API |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | unplanned | mock and real `OrchestratorApi` for the milestone's client API |
| `packages/protocol/tests/real/daemons.test.ts` | unplanned | test of the milestone's behaviour, or a test harness it needed |
