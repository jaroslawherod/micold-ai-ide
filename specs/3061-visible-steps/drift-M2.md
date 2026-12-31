# Drift of M2 from its task list

`plan-drift.sh` compares whole paths, and the task list writes short forms (`orch/`, `core/`, `client/`, `orch-tests/`). These are the
changed paths that no task of T030 to T036 names in any form.

| Path | Why |
|---|---|
| `crates/micold-core/src/coordination/project_flow.rs`, `crates/micold-core/src/coordination/mod.rs`, `crates/micold-core/src/coordination/task_flow.rs` | `platform/` imports no domain (`check-platform-imports.py`): the reading of a bundle into `ProjectFlow` is domain code, and `PromptForm` moved to the client API, which `task_flow` takes it from (T034) |
| `crates/micold-core/src/platform/client_api/messages.rs`, `crates/micold-core/src/platform/client_api/mod.rs` | the request and its answer (T034) |
| `crates/micold-orchestrator/src/coordination/mod.rs`, `crates/micold-orchestrator/src/coordination/operations/mod.rs`, `crates/micold-orchestrator/src/coordination/service.rs` | list the new files and hold the two turns of the readings (T033, T034) |
| `crates/micold-orchestrator/src/coordination/flow_source.rs` | says whether a project has flow files (T034) |
| `crates/micold-orchestrator/src/coordination/holds.rs` | its list of all requests has the new one (T034) |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs` | lists the two new test files (T030, T032) |
| `apps/client/src/features/workspaces/OrchestratorProjects.tsx` | a viewer has a projects page of its own (T031, D34) |
| `apps/client/src/features/coordination/stepTexts.tsx`, `apps/client/src/ui/AppBanner.tsx` | the repository's name beside the commit, paths set as code, a busy action of a banner (T035) |
| `apps/client/tests/features/workspaces/projectFlow.test.tsx` | component tests of the group, for CI's coverage of changed lines (T035) |
| `apps/client/e2e/settings-layout.spec.ts`, `apps/client/tests/features/platform/settings/SettingsPage.test.tsx`, `apps/client/tests/features/platform/sidebar/readOnly.test.tsx` | existing tests that count the groups, the reads and the buttons (T035) |
| `packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/real/projectFlow.test.ts` | the request in the protocol package and its tests (T034) |
| `mise.toml`, `docs/development/client.md` | say that `client-e2e-real` runs one case more (T032) |
| `crates/micold-core/src/platform/client_api/flow_refusal.rs`, `crates/micold-core/tests/task_flow.rs`, `apps/client/src/features/coordination/board.ts`, `apps/client/tests/features/coordination/board.test.tsx`, `apps/client/tests/i18n/access-refusals.test.ts` | the reason `still_being_read` and its words (review A round 1, A-F1) |
| `apps/client/src/features/workspaces/ProjectRepositories.tsx`, `apps/client/src/platform/api/useRead.ts`, `apps/client/src/features/workspaces/ProjectCard.tsx`, `apps/client/tests/features/workspaces/orchestratorProjects.test.tsx` | the flow is read again when the repositories or the token change (A-F2) |
