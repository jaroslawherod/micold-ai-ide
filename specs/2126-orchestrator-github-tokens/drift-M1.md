# Plan drift, M1

| Path | Reason |
|---|---|
| `crates/micold-core/src/github_token_store.rs` | T001/T008's `core/github_token_store.rs`: the task text abbreviates `crates/micold-core/src/`. |
| `crates/micold-core/src/project_registry.rs` | T006/T011's `core/project_registry.rs`, same abbreviation. |
| `crates/micold-core/src/client_api/messages.rs`, `crates/micold-core/src/client_api/classify.rs` | T009's `client_api/{messages,classify}.rs`: the brace form is not matched by the drift check. |
| `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` | T009's regenerated artifacts, written by `scripts/api-types.sh` (the script itself is run, not edited; `scripts/api-types.sh --check --ts-only` reports both current). |
| `packages/protocol/src/api.ts`, `packages/protocol/src/mock/index.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts` | T004/T013: the new requests on the `OrchestratorApi` interface, the mock and the real client, which T004's jest drives. |
| `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/real/githubTokens.test.ts` | T004's protocol jest. |
| `apps/client/src/features/settings/OrchestratorGithubTokens.tsx`, `apps/client/src/features/settings/SettingsDialog.tsx`, `apps/client/src/components/SecretInput.tsx` | T013's section under `apps/client/src/features/`, mounted in the settings dialog, and its shared secret input. |
| `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json` | T013's en and pl strings. |
| `apps/client/src/features/session/errors.ts` | T013: the client's message for the new `duplicate_name` error code. |
| `apps/client/tests/settings/orchestratorTokens.test.tsx` | T004's client jest for the section. |
| `apps/client/tests/i18n/catalog.test.ts` | T005, as its line now says: the catalogs live in the client. |
| `apps/client/e2e/settings-tokens.spec.ts` | T014's Playwright spec. |
| `crates/micold-daemon/migrations/postgres/0002_github_tokens.sql`, `crates/micold-daemon/migrations/sqlite/0002_github_tokens.sql` | T010's migration 0002, one per dialect. |
| `crates/micold-daemon/src/orchestrator/db/mod.rs`, `crates/micold-daemon/src/orchestrator/mod.rs` | T010: `pub mod tokens` in each; `mod.rs` opens the `TokenService` beside the registry store at start-up and passes it to `serve`. |
| `crates/micold-daemon/src/orchestrator/directory.rs` | T010's routing: the client API reaches the store through the directory (`github_token_store`, `with_tokens`), not `hub.rs`. |
| `crates/micold-daemon/tests/orchestrator/main.rs`, `crates/micold-daemon/tests/orchestrator/ws_support.rs` | T002/T003: wire the two new test files and serve the API with a token store and a chosen role. |
| `crates/micold-daemon/tests/orchestrator/store_migrations.rs`, `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0002.sql`, `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0002.sql` | T010: the migration tests assumed one shipped migration; they now count them and seed a v0002 fixture per dialect. |

Missing paths:

- `hub.rs`: T010 names `ws.rs`/`hub.rs` for routing; the token requests never reach a daemon, so they are answered in `ws.rs` through `directory.rs` (row above) and `hub.rs` is not edited.
- `link.rs`: T007/T012's link-level range check is not needed while the production range is PV only; the existing `tests/orchestrator/version_mismatch.rs` covers the refusal. T007's line now says so.
- `scripts/api-types.sh`: run to regenerate, not edited (row above).
- `core/github_token_store.rs`, `core/project_registry.rs`: abbreviations of the full paths in the first two rows.
