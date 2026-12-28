# Plan drift, M12

Against `85e3d5de2`, the end of M11; what the whole branch has beside is in `drift-M11.md`.

| Path | Reason |
|---|---|
| `crates/micold-core/src/access/credential_shape.rs` | N2 and N3 of the review of M11 |
| `crates/micold-core/src/coordination/worker_settings_view.rs` | T092: the names and checks of the settings |
| `crates/micold-core/src/coordination/worker_tuning/proposal.rs` | T092: the module of `worker_tuning.rs` for proposals |
| `crates/micold-core/src/fleet/daemon_instance/worker_settings.rs` | T092: beside the files that the task names, or the module list, or its test |
| `crates/micold-core/src/fleet/provisioning/worker_file.rs` | T089, T092: the additions in `worker.toml` |
| `crates/micold-core/src/fleet/worker_report.rs` | T089: the cause of another CLI |
| `crates/micold-core/src/platform/client_api/messages.rs` | T092: the comment of the setting names |
| `crates/micold-core/src/platform/mcp/errors.rs` | T092: `not_supported_yet` has no use any more |
| `crates/micold-core/src/platform/mcp/tools.rs` | T092: the coordinator is told the new settings |
| `crates/micold-core/src/sessions/additions.rs` | T089, T091, T092: what an addition can hold and what a hook may say (core), the plugin directory (daemon, named by its short path) |
| `crates/micold-core/src/sessions/mod.rs` | T092: beside the files that the task names, or the module list, or its test |
| `crates/micold-core/src/sessions/provider.rs` | T090 names it by its short path |
| `crates/micold-daemon/src/platform/cli.rs` | T091 names it by its short path |
| `crates/micold-daemon/src/platform/state.rs` | T089, T090: the launch of a session; N1 of the review of M11 |
| `crates/micold-daemon/src/sessions/additions.rs` | T089, T091, T092: what an addition can hold and what a hook may say (core), the plugin directory (daemon, named by its short path) |
| `crates/micold-daemon/src/sessions/hook_guard.rs` | T091 names it by its short path |
| `crates/micold-daemon/src/sessions/mod.rs` | T092: beside the files that the task names, or the module list, or its test |
| `crates/micold-daemon/src/sessions/startup_script.rs` | T089: what the pod was made with, and the report of it |
| `crates/micold-daemon/tests/config_load.rs` | the file has a new field |
| `crates/micold-daemon/tests/mcp_binding_spawn.rs` | T089, T090: the stand that records the arguments of a launch |
| `crates/micold-daemon/tests/session_records_restore.rs` | N1 of the review of M11 |
| `crates/micold-orchestrator/src/coordination/worker_diagnostics.rs` | T092: beside the files that the task names, or the module list, or its test |
| `crates/micold-orchestrator/src/coordination/worker_proposals.rs` | T092: beside the files that the task names, or the module list, or its test |
| `crates/micold-orchestrator/src/coordination/worker_settings.rs` | T092: beside the files that the task names, or the module list, or its test |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_proposals.rs` | T092: beside the files that the task names, or the module list, or its test |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_script.rs` | T092: beside the files that the task names, or the module list, or its test |
| `docs/user-guide/agent-tools.md` | T092: the tool takes the new settings |
| `packages/protocol/schema/client-api.schema.json` | generated from `messages.rs` |
| `packages/protocol/src/generated/client-api.ts` | generated from `messages.rs` |
| `core/coordination/worker_tuning.rs` | T092: the checks are in its module `worker_tuning/proposal.rs` |
| `core/fleet/provisioning/pod.rs` | T092: it writes `worker.toml` as it is; the content is in `worker_file.rs` |
| `core/sessions/provider.rs` | the short path of a file that the diff has |
| `daemon/platform/cli.rs` | the short path of a file that the diff has |
| `daemon/sessions/additions.rs` | the short path of a file that the diff has |
| `daemon/sessions/hook_guard.rs` | the short path of a file that the diff has |
