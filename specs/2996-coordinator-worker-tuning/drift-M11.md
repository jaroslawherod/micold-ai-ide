# Plan drift, M11

Checked at `fbb75eeaf`, after #3055 (Kubernetes is the only runtime) and #3039 (the bottom of the main screen).

| Path | Task | Reason |
|---|---|---|
| every existing path of T080 to T097 | all | still there: #3055 removed the container sandbox, SSH and the sidecar, none of which a task of delivery 2 names. The daemon's own `[startup]` script (`daemon/platform/startup_script.rs`) stays |
| `crates/micold-core/src/access/redact.rs` | T081 | its test for a known token is used by `credential_shape.rs` |
| `crates/micold-core/src/access/mod.rs` | T081 | the new module |
| `crates/micold-core/src/access/credential_shape.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/coordination/placement.rs` | T086 | the report travels in `DaemonFacts`, which is no longer `Copy` |
| `crates/micold-core/src/coordination/worker_settings_view.rs` | T082, T086, T087 | what the diagnostics and the settings of a project show |
| `crates/micold-core/src/coordination/worker_tuning.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/coordination/worker_tuning/proposal.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/fleet/daemon_instance/worker_settings.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/fleet/daemon_instance/workload.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/fleet/facts.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/fleet/mod.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/fleet/provisioning/mod.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/fleet/provisioning/pod.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/fleet/provisioning/worker_file.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-core/src/fleet/worker_report.rs` | T084, T086 | the report of a worker, on both sides of the link |
| `crates/micold-core/src/platform/client_api/messages.rs` | T082, T086, T087 | what the diagnostics and the settings of a project show |
| `crates/micold-core/src/platform/client_api/worker_tuning.rs` | T082, T086, T087 | what the diagnostics and the settings of a project show |
| `crates/micold-core/src/platform/mcp/tools.rs` | T082, T086, T087 | what the diagnostics and the settings of a project show |
| `crates/micold-core/src/platform/protocol/messages.rs` | T086 | the report travels in `DaemonFacts`, which is no longer `Copy` |
| `crates/micold-core/src/review/mod.rs` | T082 | the difference of two texts |
| `crates/micold-core/src/review/text_diff.rs` | T082 | the difference of two texts |
| `crates/micold-core/src/sessions/session_env.rs` | T084, T085 | the start of a session waits for the script and has the variables |
| `crates/micold-core/src/workspaces/env_include.rs` | T084, T085 | the start of a session waits for the script and has the variables |
| `crates/micold-daemon/src/fleet/facts_readings.rs` | T086 | the report travels in `DaemonFacts`, which is no longer `Copy` |
| `crates/micold-daemon/src/fleet/orchestrator_link/dial.rs` | T086 | the report travels in `DaemonFacts`, which is no longer `Copy` |
| `crates/micold-daemon/src/fleet/orchestrator_link/facts.rs` | T086 | the report travels in `DaemonFacts`, which is no longer `Copy` |
| `crates/micold-daemon/src/platform/config_load.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-daemon/src/platform/runtime.rs` | T084, T085 | the start of a session waits for the script and has the variables |
| `crates/micold-daemon/src/platform/server.rs` | T084, T085 | the start of a session waits for the script and has the variables |
| `crates/micold-daemon/src/platform/state.rs` | T084, T085 | the start of a session waits for the script and has the variables |
| `crates/micold-daemon/src/sessions/mod.rs` | T084, T085 | the start of a session waits for the script and has the variables |
| `crates/micold-daemon/src/sessions/resume_hold.rs` | T084, T085 | the start of a session waits for the script and has the variables |
| `crates/micold-daemon/src/sessions/startup_script.rs` | T084, T085 | the start of a session waits for the script and has the variables |
| `crates/micold-daemon/src/workspaces/ops.rs` | T084, T085 | the start of a session waits for the script and has the variables |
| `crates/micold-daemon/tests/hold_resume.rs` | T083 to T088 | the tests of the milestone, or their shared stand |
| `crates/micold-daemon/tests/main.rs` | T083 to T088 | the tests of the milestone, or their shared stand |
| `crates/micold-orchestrator/migrations/postgres/0041_worker_script.sql` | T086 | migration 0041, named without its path |
| `crates/micold-orchestrator/migrations/sqlite/0041_worker_script.sql` | T086 | migration 0041, named without its path |
| `crates/micold-orchestrator/src/coordination/coordinator_calls.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-orchestrator/src/coordination/worker_diagnostics.rs` | T082, T086, T087 | what the diagnostics and the settings of a project show |
| `crates/micold-orchestrator/src/coordination/worker_evidence_store.rs` | T082, T086, T087 | the SQL of the stores beside the files that the tasks name |
| `crates/micold-orchestrator/src/coordination/worker_pods.rs` | T086 | what a look carries to the next one |
| `crates/micold-orchestrator/src/coordination/worker_proposals.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-orchestrator/src/coordination/worker_proposals_store.rs` | T082, T086, T087 | the SQL of the stores beside the files that the tasks name |
| `crates/micold-orchestrator/src/coordination/worker_resize.rs` | T086 | the report travels in `DaemonFacts`, which is no longer `Copy` |
| `crates/micold-orchestrator/src/coordination/worker_settings.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-orchestrator/src/coordination/worker_settings_store.rs` | T082, T086, T087 | the SQL of the stores beside the files that the tasks name |
| `crates/micold-orchestrator/src/fleet/facts.rs` | T086 | the report travels in `DaemonFacts`, which is no longer `Copy` |
| `crates/micold-orchestrator/src/fleet/link.rs` | T086 | the report travels in `DaemonFacts`, which is no longer `Copy` |
| `crates/micold-orchestrator/src/fleet/listener/executor.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-orchestrator/src/fleet/provisioning/pod.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-orchestrator/src/fleet/provisioning/worker_settings.rs` | T081 to T083, T086 | the task names it by its short path, or the file is a neighbour that its change needs |
| `crates/micold-orchestrator/tests/fixtures/orchestrator/postgres/v0041.sql` | T086 | the migration tests: each version has its seed |
| `crates/micold-orchestrator/tests/fixtures/orchestrator/sqlite/v0041.sql` | T086 | the migration tests: each version has its seed |
| `crates/micold-orchestrator/tests/orchestrator/board.rs` | T086 | `DaemonFacts` has one field more and is no longer `Copy` |
| `crates/micold-orchestrator/tests/orchestrator/board_sessions.rs` | T086 | `DaemonFacts` has one field more and is no longer `Copy` |
| `crates/micold-orchestrator/tests/orchestrator/queue.rs` | T086 | `DaemonFacts` has one field more and is no longer `Copy` |
| `crates/micold-orchestrator/tests/orchestrator/start_flow.rs` | T086 | `DaemonFacts` has one field more and is no longer `Copy` |
| `crates/micold-orchestrator/tests/orchestrator/store_migrations.rs` | T086 | the migration tests: each version has its seed |
| `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs` | T083 to T088 | the tests of the milestone, or their shared stand |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs` | T083 to T088 | the tests of the milestone, or their shared stand |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_proposals.rs` | T083 to T088 | the tests of the milestone, or their shared stand |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_secrecy.rs` | T083 to T088 | the tests of the milestone, or their shared stand |
| `crates/micold-orchestrator/tests/orchestrator/ws_facts.rs` | T086 | `DaemonFacts` has one field more and is no longer `Copy` |
| `crates/micold-orchestrator/tests/pod_home.rs` | T083 to T088 | the tests of the milestone, or their shared stand |
| `crates/micold-daemon/tests/mcp/ops_extraction.rs` | T084 | review round 1, F7: a delete does not wait for the script |
| `crates/micold-daemon/tests/session_records_restore.rs` | T084 | review round 1, F5: a session restored while the script runs |
| `docs/user-guide/agent-tools.md` | T081, T082, T086, T087 | the tools page has to name each event and value of a tool |
| `packages/protocol/schema/client-api.schema.json` | T082, T087 | the generated types |
| `packages/protocol/src/generated/client-api.ts` | T082, T087 | the generated types |
| `crates/micold-orchestrator/migrations/{postgres,sqlite}/0042_worker_script.sql`, `tests/fixtures/orchestrator/{postgres,sqlite}/v0042.sql` | T086 | found at close: the files named 0041 above; they have another number on main |
| `crates/micold-daemon/src/sessions/input_queues.rs`, `scripts/checks/platform-imports.baseline` | T084 | found at close: the hold of the start-up script beside the orchestrator's (D94), and its imports in `state.rs` |

The script reports the short paths of the tasks (`core/...`, `orch/...`, `daemon/...`) as missing; the files are there under `crates/`. `daemon/sessions/session_exec.rs` needed no change (D95).
