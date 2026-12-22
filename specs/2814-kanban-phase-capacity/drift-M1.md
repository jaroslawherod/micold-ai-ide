# Plan drift, M1

One row for each changed file that `scripts/autopilot/plan-drift.sh` does not match to a path in tasks.md. The script does
not expand a brace list and knows no `.tsx`, `.ts` or `.sql` path, so many of them are planned. *Task* is the task that
covers the file; `none` is real drift, with its reason.

| Path | Task | Reason |
|---|---|---|
| `apps/client/e2e/coordinator-board.spec.ts` | T010 | named by the task in a short form |
| `apps/client/e2e/helpers.ts` | T010 | the helper that seeds the board |
| `apps/client/e2e/pseudo.spec.ts` | T010 | named as `{pseudo,rtl,screenshots}` |
| `apps/client/e2e/rtl.spec.ts` | T010 | named as `{pseudo,rtl,screenshots}` |
| `apps/client/e2e/screenshots.spec.ts` | T010 | named as `{pseudo,rtl,screenshots}` |
| `apps/client/e2e/stack/coordinator-journey.spec.ts` | T022 | named in a brace list |
| `apps/client/e2e/stack/coordinator-queue.spec.ts` | T022 | named in a brace list |
| `apps/client/e2e/stack/fake-cli/claude` | none | the fake CLI reads its `@tools` line only: the orchestrator adds what PLAN asks below the brief |
| `apps/client/src/components/BoardColumn.tsx` | T019 | `.tsx` is not in the script's list of endings |
| `apps/client/src/features/coordinators/BoardItem.tsx` | T019 | named in a brace list |
| `apps/client/src/features/coordinators/BoardPane.tsx` | T019 | named in a brace list |
| `apps/client/src/features/coordinators/board.ts` | T019 | named in a brace list |
| `apps/client/src/features/coordinators/QueuePane.tsx` | T019 | removed: the board replaces it |
| `apps/client/src/features/coordinators/CoordinatorPage.tsx` | none | shows the board in place of the queue |
| `apps/client/src/features/coordinators/PrChip.tsx` | none | the reason a PR is unreadable has one text for chip and board |
| `apps/client/src/features/session/errors.ts` | none | the text of the new refusal `invalid_kanban` |
| `apps/client/src/features/settings/ProjectCard.tsx` | none | holds the new group |
| `apps/client/src/features/settings/ProjectKanbanGroup.tsx` | T020 | `.tsx` is not in the script's list of endings |
| `apps/client/src/i18n/en.json` | T019, T020 | named as `{en,pl}.json` |
| `apps/client/src/i18n/pl.json` | T019, T020 | named as `{en,pl}.json` |
| `apps/client/tests/coordinators/board.test.tsx` | T009 | `.tsx` is not in the script's list of endings |
| `apps/client/tests/coordinators/queuePane.test.tsx` | T019 | removed with `QueuePane.tsx`; its cases are in `board.test.tsx` |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | none | lists `invalid_kanban` |
| `apps/client/tests/settings/projectKanbanGroup.test.tsx` | T009 | the task names `apps/client/tests/`; the card's other tests are in `settings/` |
| `crates/micold-core/src/daemon_config/tests.rs` | T004 | the test module of the file the task names |
| `crates/micold-core/src/orchestrator/board/tests.rs` | T003 | the test module of the file the task names |
| `crates/micold-core/tests/mcp_tools_catalog.rs` | T008 | the list of every tool: `record_plan` is new; no tool takes a phase or a limit |
| `crates/micold-daemon/migrations/postgres/0026_kanban.sql` | T014 | `.sql` is not in the script's list of endings |
| `crates/micold-daemon/migrations/sqlite/0026_kanban.sql` | T014 | `.sql` is not in the script's list of endings |
| `crates/micold-daemon/src/orchestrator/coordinator_runtime.rs` | none | review A F2: a removed coordinator parks the pointers of the moves it causes |
| `crates/micold-daemon/src/orchestrator/directory.rs` | none | the snapshot's boards |
| `crates/micold-daemon/src/orchestrator/outbox.rs` | none | review A F1, F2: new, what a stored change still has to tell |
| `crates/micold-daemon/src/orchestrator/tokens.rs` | none | the registry patch that carries `kanban`; owns the outbox |
| `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0026.sql` | none | the store fixture every migration adds |
| `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0026.sql` | none | the store fixture every migration adds |
| `crates/micold-daemon/tests/mcp_audit_log.rs` | none | a list of every tool: `record_plan` is new |
| `crates/micold-daemon/tests/mcp_binding_spawn.rs` | none | a list of every tool: `record_plan` is new |
| `crates/micold-daemon/tests/orchestrator/messages.rs` | T015 | the watch and the environment the task changes in `messages.rs` |
| `crates/micold-daemon/tests/orchestrator/pr_monitors.rs` | T014 | `facts_at`, in the store the task names |
| `crates/micold-daemon/tests/orchestrator/project_registry.rs` | none | review A F8: a project with board limits only is kept |
| `crates/micold-daemon/tests/orchestrator/queue.rs` | T015 | the existing queue tests on phases in place of task states |
| `crates/micold-e2e/src/fake_github.rs` | T017 | labels and comments of the fake GitHub |
| `crates/micold-e2e/src/mcp_tools.rs` | T002 | D21: the helpers take the daemon's container |
| `crates/micold-e2e/tests/tokens/support.rs` | none | D21: a caller of those helpers |
| `deploy/helm/micold/templates/_helpers.tpl` | T012 | named as "its config template" |
| `deploy/helm/micold/templates/orchestrator-config.yaml` | T012 | named as "its config template" |
| `scripts/tests/chart-defaults.test.sh` | T012 | the check of the chart's defaults |
| `scripts/tests/chart-local.test.sh` | T012 | compares the production render with main's: leaves out the new `[kanban]` tables |
| `docs/user-guide/agent-tools.md` | T023 | named in a brace list |
| `docs/user-guide/coordinators.md` | T023 | named in a brace list |
| `docs/user-guide/daemon-configuration.md` | T023 | named in a brace list |
| `docs/user-guide/projects.md` | T023 | named in a brace list |
| `docs/user-guide/web-client.md` | T023 | named in a brace list |
| `packages/protocol/schema/client-api.schema.json` | T013 | generated by `mise run api-types` |
| `packages/protocol/src/generated/client-api.ts` | T013 | generated by `mise run api-types` |
| `packages/protocol/src/api.ts` | T013 | the call `getTaskPlan` |
| `packages/protocol/src/mock/index.ts` | T013 | the fake backend |
| `packages/protocol/src/order.ts` | T013 | reducers: the boards' list |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | T013 | the real client |
| `packages/protocol/src/types.ts` | T013 | types |
| `packages/protocol/src/wire.ts` | T013 | types from the wire |
| `packages/protocol/tests/api.test.ts` | none | the interface has a new call |
| `packages/protocol/tests/mockBoardContract.test.ts` | T001 | the jest reader of the scenarios |
| `packages/protocol/tests/mockProjects.test.ts` | none | review A F8: the fake backend keeps such a project too |
| `packages/protocol/tests/queue.test.ts` | none | phases in place of states |
| `packages/protocol/tests/vectors/sidebar-order.json` | none | a generated vector: rows carry phases |

`MISSING`: `contracts/client-api.md`, `contracts/mcp-tools.md`, `data-model.md` and `scripts/check-user-guide-updated.sh` are
references, not edits. `crates/micold-core/tests/client_api_schema.rs` needs no change: it checks every type the generator finds.
`feed.rs` needs none either: it diffs whatever `diff.rs` lists.
