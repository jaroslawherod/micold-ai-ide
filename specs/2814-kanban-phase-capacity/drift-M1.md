# Plan drift, M1

Most `UNPLANNED` lines are paths that tasks.md names in a short form (`{pseudo,rtl,screenshots}.spec.ts`, `BoardItem.tsx` beside
its folder); `plan-drift.sh` does not expand them. The paths no task names, with the reason:

| Path | Reason |
|---|---|
| `apps/client/e2e/stack/fake-cli/claude` | The fake CLI reads its `@tools` line only: the orchestrator now adds what PLAN asks of the worker below the brief. |
| `apps/client/src/features/coordinators/{CoordinatorPage,PrChip}.tsx` | The page shows the board in place of the queue; the reason a PR is unreadable has one text for both. |
| `apps/client/src/features/session/errors.ts`, `apps/client/tests/i18n/refusal-reasons.test.ts` | The text of the new refusal `invalid_kanban`. |
| `apps/client/src/features/settings/ProjectCard.tsx` | Holds the new group. |
| `apps/client/tests/settings/projectKanbanGroup.test.tsx` | T009 names `apps/client/tests/`; the card's other tests are in `settings/`. |
| `crates/micold-core/src/orchestrator/board/tests.rs`, `crates/micold-core/src/daemon_config/tests.rs` | The test modules of the files the tasks name. |
| `crates/micold-core/tests/mcp_tools_catalog.rs`, `crates/micold-daemon/tests/{mcp_audit_log,mcp_binding_spawn}.rs` | Lists of every tool: `record_plan` is new; no tool takes a phase or a limit. |
| `crates/micold-daemon/src/orchestrator/{directory,tokens}.rs` | The snapshot's boards, and the registry patch that carries `kanban`. |
| `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0026.sql` | The store fixture each migration adds. |
| `crates/micold-e2e/tests/tokens/support.rs` | D21: the helpers take the daemon's container. |
| `deploy/helm/micold/templates/{_helpers.tpl,orchestrator-config.yaml}`, `scripts/tests/chart-defaults.test.sh` | The config template of T012 and its check. |
| `packages/protocol/tests/{api,queue}.test.ts`, `packages/protocol/tests/vectors/sidebar-order.json` | Phases in place of states, the new call, and a generated vector. |

`MISSING`: `contracts/client-api.md`, `contracts/mcp-tools.md`, `data-model.md` and `scripts/check-user-guide-updated.sh` are
references, not edits. `crates/micold-core/tests/client_api_schema.rs` needs no change: it checks every type the generator finds.
`feed.rs` needs none either: it diffs whatever `diff.rs` lists.
