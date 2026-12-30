# Plan drift, M2

Why each path that `plan-drift.sh` reports differs from the paths tasks.md names.

## Changed and not named

The page, its cards, ways in and tests (T074-T077). tasks.md names the client's files as `tokenUse/{...}`, `tests/...{list,measures}` and short names, which the script does not expand. `OrchestratorProjects` carries the viewer's project link (D60); `Section`, `format` and `useTokenUse` are shared by the new cards; `SessionsCard` (deleted) is replaced by `UseList`; `page.test`, `render`, `deskHeader`, `orchestratorProjects` and `workerSettings` tests follow those changes.

- apps/client/app/(app)/token-use.tsx
- apps/client/e2e/token-use.spec.ts
- apps/client/src/features/coordination/desk/useCoordinatorActions.tsx
- apps/client/src/features/sessions/tokenUse/Beside.tsx
- apps/client/src/features/sessions/tokenUse/MeasuresCard.tsx
- apps/client/src/features/sessions/tokenUse/PartsCard.tsx
- apps/client/src/features/sessions/tokenUse/PeriodField.tsx
- apps/client/src/features/sessions/tokenUse/Section.tsx
- apps/client/src/features/sessions/tokenUse/SessionsCard.tsx
- apps/client/src/features/sessions/tokenUse/SourcesCard.tsx
- apps/client/src/features/sessions/tokenUse/TokenUsePage.tsx
- apps/client/src/features/sessions/tokenUse/ToolsCard.tsx
- apps/client/src/features/sessions/tokenUse/TotalCard.tsx
- apps/client/src/features/sessions/tokenUse/UseList.tsx
- apps/client/src/features/sessions/tokenUse/format.ts
- apps/client/src/features/sessions/tokenUse/useTokenUse.ts
- apps/client/src/features/workspaces/OrchestratorProjects.tsx
- apps/client/src/features/workspaces/ProjectCard.tsx
- apps/client/src/i18n/en.json
- apps/client/src/i18n/pl.json
- apps/client/tests/features/coordination/desk/deskHeader.test.tsx
- apps/client/tests/features/sessions/tokenUse/list.test.tsx
- apps/client/tests/features/sessions/tokenUse/measures.test.tsx
- apps/client/tests/features/sessions/tokenUse/page.test.tsx
- apps/client/tests/features/sessions/tokenUse/render.tsx
- apps/client/tests/features/workspaces/orchestratorProjects.test.tsx
- apps/client/tests/features/workspaces/workerSettings.test.tsx

The view types and arithmetic (T067, T072: `TU/view.rs`), their wire types and generated schema (T067, T072), and the mock (T073).

- crates/micold-core/src/platform/client_api/token_use.rs
- crates/micold-core/src/sessions/token_use/view.rs
- crates/micold-core/tests/client_api_vectors.rs
- packages/protocol/schema/client-api.schema.json
- packages/protocol/src/api.ts
- packages/protocol/src/generated/client-api.ts
- packages/protocol/src/mock/index.ts
- packages/protocol/src/mock/tokenUse.ts
- packages/protocol/tests/mockContract.test.ts

Selection, names and removed subjects in the orchestrator (T069: `sessions/token_use/{store,view}.rs`); `directory` gives the names, `ws` routes the new subjects.

- crates/micold-orchestrator/src/sessions/token_use/view.rs
- crates/micold-orchestrator/src/fleet/directory.rs
- crates/micold-orchestrator/src/platform/ws.rs

Token use started once per daemon (fix found while writing T065's e2e test).

- crates/micold-daemon/src/sessions/token_use/collector.rs
- crates/micold-daemon/tests/token_use.rs

The user guide (T078); the web client page links the new page.

- docs/user-guide/web-client.md

The kit's text field (found by this milestone's checks): the project's new link moved a prompt field to the window's edge, where Tab left it cut (`focus-ring.spec.ts`); a focused multiline field now scrolls into view.

- apps/client/src/ui/AppTextField.tsx

## Named and not changed

- `TU/view.rs` is `crates/micold-core/src/sessions/token_use/view.rs`, changed; `analysis.md`, `ui.md` are cited, not edited; `client-api.md` is `contracts/client-api.md`, changed (D58).
- `crates/micold-core/tests/fixtures/transcripts/real-sizes.json`, `TU/estimate.rs` and `token_use_transcripts.rs`: T064, not ticked. It needs sizes from the owner's pods; the constants and the test follow in M3.
