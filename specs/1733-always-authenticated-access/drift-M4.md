# Plan drift, M4

| Path | Reason |
|---|---|
| `crates/micold-core/src/orchestrator/users.rs` (new), `crates/micold-core/src/orchestrator/mod.rs` | The owner operations (rules plus one audit entry each) sit in one core module beside `signin.rs`, so the socket adapter and the offline CLI call the same code; T038 names `auth.rs` for the store half only. T037's unit tests for the operations live in it. |
| `crates/micold-core/src/orchestrator/flow.rs` | `SignInFlow` gains `link_user` for purpose `link` (T040). |
| `crates/micold-core/src/client_api/messages.rs`, `crates/micold-core/src/client_api/classify.rs` | T039's four WS messages (`invite_create`, `user_set_role`, `user_remove`, `identity_unlink`), `UserRole` and `CreatedInvite`, classified owner-only (`SettingsWrite`). |
| `crates/micold-daemon/src/orchestrator/user_ops.rs` (new), `crates/micold-daemon/src/orchestrator/ws.rs`, `crates/micold-daemon/src/orchestrator/mod.rs` | The adapter that runs the core operations off the runtime and publishes `AuthEvent`s (T039); `ApiOptions.users`; `Connection` keeps its user id. T039 names `signin.rs`, which holds no adapter code. |
| `crates/micold-daemon/src/orchestrator/auth_check.rs` (new), `orchestrator/mod.rs` | T042's validator is its own module (`config.rs` keeps `AuthSettings`, unchanged: `config.rs` is MISSING from the diff on purpose); `mod.rs` runs it at start-up and dispatches `orchestrator config check`. |
| `crates/micold-daemon/tests/orchestrator/main.rs`, `crates/micold-daemon/tests/orchestrator/ws_users.rs` (new) | The in-process counterpart of T036, so CI sees the operations without kind. |
| `crates/micold-daemon/tests/orchestrator/store_suite.rs`, `crates/micold-daemon/tests/orchestrator/store_scan.rs` | T037's store cases (last owner, concurrent mutual demotion x20, last identity, bootstrap reset) run on memory and SQLite through the shared suite and its key-material scan. |
| `crates/micold-e2e/src/secret_scan.rs` (new), `crates/micold-e2e/src/lib.rs` | T044's helper. |
| `crates/micold-e2e/src/cluster.rs` | `bootstrap_reset` and `config_check` run the offline commands in the pod. |
| `crates/micold-e2e/tests/auth/main.rs`, `crates/micold-e2e/tests/auth/support.rs` | `mod ops`; the hook's `GET /audit` and `GET /dump` reads (`auth_cli.rs`'s test-control) for the secret scan. |
| `scripts/e2e-bindrule-release.sh` (new), `scripts/e2e-kind.sh`, `scripts/tests/e2e-kind.test.sh` | The kind release for "non-loopback bind without a provider never becomes Ready" (T036), installed by a script like T048a and T048b. `deploy/helm/micold/ci/auth.yaml` is MISSING from the diff on purpose: the release is `ci/auth.yaml` plus `--set orchestrator.api.bindAll=true`. |
| `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` | The output of `scripts/api-types.sh` (T039), which is run, not edited (MISSING for that reason). |
| `packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`, `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/real/users.test.ts` (new) | T043: the four operations on `OrchestratorApi`, the real client, the mock with the orchestrator's rules, and their jest tests. No client screen is touched, so there is no i18n key (no half-wired UI: the user-management screens are #1734). |
