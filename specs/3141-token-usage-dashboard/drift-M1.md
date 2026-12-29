# Plan drift, M1

Why each path that `plan-drift.sh` reports differs from the paths tasks.md names.

## Changed and not named

The page, its kit part, ways in and tests (T052-T058, T060). tasks.md writes the client as `client` or `apps/client/src/features/...` with braces and wildcards, which the script does not expand. `SessionContent`, `Switching`, `sessionHeader`, `readOnly` and the two coordinator specs change because a viewer now has a card and a session menu for Token use.

- apps/client/app/(app)/token-use.tsx
- apps/client/e2e/coordinator-approval.spec.ts
- apps/client/e2e/coordinator-board.spec.ts
- apps/client/e2e/token-use.spec.ts
- apps/client/playwright.real.config.ts
- apps/client/src/features/coordination/BoardItem.tsx
- apps/client/src/features/coordination/desk/WorkerList.tsx
- apps/client/src/features/sessions/SessionContent.tsx
- apps/client/src/features/sessions/tokenUse/Figure.tsx
- apps/client/src/features/sessions/tokenUse/PartsCard.tsx
- apps/client/src/features/sessions/tokenUse/Section.tsx
- apps/client/src/features/sessions/tokenUse/SessionsCard.tsx
- apps/client/src/features/sessions/tokenUse/SourcesCard.tsx
- apps/client/src/features/sessions/tokenUse/TokenUsePage.tsx
- apps/client/src/features/sessions/tokenUse/ToolsCard.tsx
- apps/client/src/features/sessions/tokenUse/TotalCard.tsx
- apps/client/src/features/sessions/tokenUse/format.ts
- apps/client/src/features/sessions/tokenUse/open.ts
- apps/client/src/features/sessions/tokenUse/useTokenUse.ts
- apps/client/src/ui/AppTable.tsx
- apps/client/src/ui/ShareBar.tsx
- apps/client/src/ui/index.ts
- apps/client/tests/features/sessions/SessionContent.test.tsx
- apps/client/tests/features/sessions/Switching.test.tsx
- apps/client/tests/features/sessions/sessionHeader.test.tsx
- apps/client/tests/features/sessions/tokenUse/page.test.tsx
- apps/client/tests/features/sessions/transcript/readOnly.test.tsx
- apps/client/tests/ui/kit.test.tsx

Existing suites and the provider that the new message, records and launch note touch (T031-T051).

- crates/micold-core/src/sessions/provider.rs
- crates/micold-core/tests/client_api_vectors.rs
- crates/micold-core/tests/documentation_is_not_read.rs
- crates/micold-core/tests/protocol_roundtrip.rs

The analysis (T002-T022, T045-T048), written in tasks.md as `TU/...`. `transcript.rs` also has the fix the smoke check found (contracts/analysis.md 1).

- crates/micold-core/src/sessions/token_use/context.rs
- crates/micold-core/src/sessions/token_use/day.rs
- crates/micold-core/src/sessions/token_use/day_tests.rs
- crates/micold-core/src/sessions/token_use/estimate.rs
- crates/micold-core/src/sessions/token_use/kinds.rs
- crates/micold-core/src/sessions/token_use/labels.rs
- crates/micold-core/src/sessions/token_use/outputs.rs
- crates/micold-core/src/sessions/token_use/owner.rs
- crates/micold-core/src/sessions/token_use/part.rs
- crates/micold-core/src/sessions/token_use/record.rs
- crates/micold-core/src/sessions/token_use/split.rs
- crates/micold-core/src/sessions/token_use/transcript.rs
- crates/micold-core/src/sessions/token_use/turns.rs
- crates/micold-core/src/sessions/token_use/view.rs

Recorded transcripts (T001), named there by file name pattern only.

- crates/micold-core/tests/fixtures/transcripts/compact.jsonl
- crates/micold-core/tests/fixtures/transcripts/fork.jsonl
- crates/micold-core/tests/fixtures/transcripts/subagents/agent-a3b6d004d8873a0df.jsonl
- crates/micold-core/tests/fixtures/transcripts/subagents/agent-a3b6d004d8873a0df.meta.json
- crates/micold-core/tests/fixtures/transcripts/tool-reference.jsonl
- crates/micold-core/tests/fixtures/transcripts/tools-subagent-resume.jsonl

Launch note, collector and `token-use-check` (T023-T031), and the call sites and tests of the launch that they touch.

- crates/micold-daemon/src/coordination/task_flows.rs
- crates/micold-daemon/src/coordination/task_flows/tests.rs
- crates/micold-daemon/src/platform/task_flows.rs
- crates/micold-daemon/src/sessions/token_use/check.rs
- crates/micold-daemon/src/sessions/token_use/launch_note.rs
- crates/micold-daemon/src/sessions/token_use/transcripts.rs
- crates/micold-daemon/tests/mcp_binding_spawn.rs

The migration and its schema fixtures (T033).

- crates/micold-orchestrator/migrations/postgres/0048_token_use.sql
- crates/micold-orchestrator/migrations/sqlite/0048_token_use.sql
- crates/micold-orchestrator/tests/fixtures/orchestrator/postgres/v0048.sql
- crates/micold-orchestrator/tests/fixtures/orchestrator/sqlite/v0048.sql

Store, ingest, drain, view over the API and their tests (T032-T051).

- crates/micold-orchestrator/src/coordination/daemons.rs
- crates/micold-orchestrator/src/coordination/holds.rs
- crates/micold-orchestrator/src/coordination/pod_ports.rs
- crates/micold-orchestrator/src/fleet/directory.rs
- crates/micold-orchestrator/src/fleet/directory/for_coordination.rs
- crates/micold-orchestrator/src/fleet/provisioning/fake.rs
- crates/micold-orchestrator/src/platform/feed.rs
- crates/micold-orchestrator/src/platform/ws.rs
- crates/micold-orchestrator/src/sessions/token_use/ingest.rs
- crates/micold-orchestrator/src/sessions/token_use/store.rs
- crates/micold-orchestrator/tests/orchestrator/board.rs
- crates/micold-orchestrator/tests/orchestrator/flow_worker.rs
- crates/micold-orchestrator/tests/orchestrator/main.rs

The client API message, its generated types, schema and mock (T049-T051).

- packages/protocol/schema/client-api.schema.json
- packages/protocol/src/api.ts
- packages/protocol/src/generated/client-api.ts
- packages/protocol/src/mock/index.ts
- packages/protocol/src/mock/tokenUse.ts
- packages/protocol/src/order.ts
- packages/protocol/src/real/RealOrchestratorApi.ts
- packages/protocol/src/types.ts
- packages/protocol/src/wire.ts
- packages/protocol/tests/api.test.ts
- packages/protocol/tests/mockContract.test.ts

Smoke check (T062): its judge, named there through the shell script, and its line in the e2e map.

- scripts/checks/token-use-smoke.py
- scripts/ci/ci-e2e-map.txt

## Changed by the fixes of review round 1

The phone's Workers view got the same *Token use* item as the desk's (one component for both), numeric columns and row links needed two kit options, and the terminal teardown paths have a test target of their own.

- apps/client/src/features/coordination/ChildrenPane.tsx
- apps/client/src/features/coordination/WorkerTokenMenu.tsx
- apps/client/src/ui/AppText.tsx
- apps/client/src/ui/TextLink.tsx
- apps/client/tests/features/coordination/desk/workersTable.test.tsx
- crates/micold-daemon/Cargo.toml
- crates/micold-daemon/tests/token_use_teardown.rs

## Named and not changed

These are references in the task lines (contracts and design documents to read, short forms like `TU/x.rs` or `x.json` of a pattern, scripts to run for **Verify**, and existing files that were to be compared with or that turned out to need no change). The files named `TU/...` and `tests/...json...` are changed under their full paths above. T044 names `worker_pods.rs` and `coordinator_hooks.rs` as drain callers: both removals go through `coordination/pod_ports.rs` `release_row`, so the drain stands there, once, beside the one in `fleet/provisioning/service.rs`.

- CLAUDE.md
- TU/context.rs
- TU/day.rs
- TU/estimate.rs
- TU/labels.rs
- TU/mod.rs
- TU/outputs.rs
- TU/part.rs
- TU/split.rs
- TU/transcript.rs
- TU/turns.rs
- TU/view.rs
- analysis.md
- area_backup.rs
- client-api.md
- compact.json
- contracts/analysis.md
- contracts/link.md
- conversation.json
- coordination/coordinator_hooks.rs
- coordination/worker_pods.rs
- crates/micold-core/src/sessions/secret_mask.rs
- crates/micold-core/tests/client_routing_contract.rs
- crates/micold-core/tests/role_prompt_contract.rs
- data-model.md
- flow-plugin-smoke.sh
- fork.json
- link.md
- research.md
- scripts/checks/check-doc-set-complete.sh
- scripts/dev/api-types.sh
- store_suite.rs
- tests/orchestrator/coordinator_pods.rs
- tool-reference.json
- tools-subagent-resume.json
- ui.md
- worker_tuning_e2e.rs
