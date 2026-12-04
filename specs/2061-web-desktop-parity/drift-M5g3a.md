# Plan drift, M5g3a

The design (plan.md *M5g3 design*) holds; the paths below are named by T156-T161 in prose only, or are generated.

## Unplanned paths

- Named by T157-T160: `crates/micold-core/src/orchestrator/mod.rs` (the `registry` re-exports for `Forgotten`), `crates/micold-daemon/tests/orchestrator/main.rs` (declares `ws_daemons`), `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts` (regenerated), `packages/protocol/src/api.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/index.ts` (the three methods), `packages/protocol/tests/api.test.ts` (the mock's daemon rows), `tests/real/daemons.test.ts`.
- Client: `DaemonConnections.tsx`, `SettingsDialog.tsx` (mounts the section), `features/session/errors.ts` (the `daemon_online` refusal text), `i18n/en.json`, `i18n/pl.json`, `tests/i18n/refusal-reasons.test.ts` (lists the new reason), `tests/settings/daemons.test.tsx`, `e2e/daemons.spec.ts`.
- `plan-drift.sh` does not match `ts`/`tsx`, `json` or `md`; the list above covers what it reports.
