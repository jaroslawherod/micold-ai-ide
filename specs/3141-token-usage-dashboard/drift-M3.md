# Plan drift, M3

Why each path that `plan-drift.sh` reports differs from the paths tasks.md names.

## Changed and not named

The rules and the comparisons (T080-T083: `TU/{suggest,compare,view}.rs`), their wire types, the request and its class (T085), with the generated schema.

- crates/micold-core/src/platform/client_api/classify.rs
- crates/micold-core/src/platform/client_api/token_use.rs
- crates/micold-core/src/sessions/token_use/compare.rs
- crates/micold-core/src/sessions/token_use/mod.rs
- crates/micold-core/src/sessions/token_use/suggest.rs
- crates/micold-core/src/sessions/token_use/view.rs
- crates/micold-core/tests/client_api_vectors.rs
- packages/protocol/schema/client-api.schema.json
- packages/protocol/src/generated/client-api.ts

`mark_suggestion` in the orchestrator (T085): `directory` carries it, `holds` says it wakes no worker, `ingest` tells a mark (it has no session) to other clients, `view` reads marks and ended tasks, `mod` wires `marks.rs`.

- crates/micold-orchestrator/src/coordination/holds.rs
- crates/micold-orchestrator/src/fleet/directory.rs
- crates/micold-orchestrator/src/sessions/token_use/ingest.rs
- crates/micold-orchestrator/src/sessions/token_use/mod.rs
- crates/micold-orchestrator/src/sessions/token_use/view.rs

T079's seeding: `restart_after` and `run_sql` take a `String` and run several statements.

- crates/micold-orchestrator/tests/orchestrator/worker_pods.rs

The client's side of the request and the mock (T086), and the page's words and tests (T087-T089: tasks.md names `tokenUse/...` in short).

- apps/client/src/features/sessions/tokenUse/format.ts
- apps/client/src/features/sessions/tokenUse/what.ts
- apps/client/src/i18n/en.json
- apps/client/src/i18n/pl.json
- apps/client/tests/features/sessions/tokenUse/measures.test.tsx
- apps/client/tests/features/sessions/tokenUse/suggestions.test.tsx
- packages/protocol/src/api.ts
- packages/protocol/src/mock/index.ts
- packages/protocol/src/mock/tokenUse.ts
- packages/protocol/src/real/RealOrchestratorApi.ts
- packages/protocol/tests/api.test.ts
- packages/protocol/tests/mockContract.test.ts

The page's cards, the dialog, the lists and the browser cases (T087-T089 name them in short, `tokenUse/{...}`); the older cards gained the anchors an evidence link scrolls to or shared formatting.

- apps/client/e2e/token-use.spec.ts
- apps/client/src/features/sessions/tokenUse/Beside.tsx
- apps/client/src/features/sessions/tokenUse/DoneDialog.tsx
- apps/client/src/features/sessions/tokenUse/DoneList.tsx
- apps/client/src/features/sessions/tokenUse/Figure.tsx
- apps/client/src/features/sessions/tokenUse/MeasuresCard.tsx
- apps/client/src/features/sessions/tokenUse/SourcesCard.tsx
- apps/client/src/features/sessions/tokenUse/SuggestionEntry.tsx
- apps/client/src/features/sessions/tokenUse/SuggestionsCard.tsx
- apps/client/src/features/sessions/tokenUse/TokenUsePage.tsx
- apps/client/src/features/sessions/tokenUse/ToolsCard.tsx
- apps/client/src/features/sessions/tokenUse/TotalCard.tsx
- apps/client/src/features/sessions/tokenUse/evidence.ts

## Named and not changed

- `TU/suggest.rs` and `TU/compare.rs` are `crates/micold-core/src/sessions/token_use/{suggest,compare}.rs`, changed; `client-api.md` is `contracts/client-api.md`, changed (D65).
