# Plan drift, M6c1

The design (plan.md *M6c design*) holds; the paths below are named by T238 in prose only, or are generated.

## Unplanned paths

- Settings half of T238, client: `apps/client/src/features/settings/PromptTemplateField.tsx` (the field), `apps/client/src/features/settings/DaemonSettingsSection.tsx` (mounts it), `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`, `apps/client/tests/settings/promptTemplate.test.tsx`.
- Settings relay, wire: `crates/micold-core/src/client_api/messages.rs` (`Settings.default_prompt_template`, `SettingsChange`), `crates/micold-daemon/src/orchestrator/directory.rs` (carries the field), `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts` (regenerated), `packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`, `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/real/settings.test.ts`.
- `docs/user-guide/web-client.md`: the user guide line for the field.
- `plan-drift.sh` does not match `ts`/`tsx`, `json` or `md`; the list above covers what it reports.
