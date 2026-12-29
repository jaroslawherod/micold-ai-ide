# Drift of M1 from its task list

Changed, and `plan-drift.sh` finds no task that names it.

| Path | Why |
|---|---|
| `crates/micold-daemon/src/platform/script_file.rs`, `crates/micold-daemon/src/access/gh_shim.rs` | the script `micold` is written as the `gh` shim is: `shell_quote` moved to the shared file, and two writers at once no longer share a temporary name (T008) |
| `crates/micold-daemon/tests/structured_session.rs` | its expected launch arguments have the new permission and text (T006, T013) |
| `crates/micold-daemon/tests/support/mcp.rs` | calls a route by its path, for `/command` beside `/mcp` (T005) |
| `crates/micold-orchestrator/tests/support/command_rig.rs` | the setup that `command_e2e` and `command_real_cli` share (T017, T018) |
| `docs/development/ci-pipeline.md` | names the new step of `test-extras` (T018) |
| `scripts/checks/platform-imports.baseline` | one entry less: `state.rs` no longer calls `coordinator_permissions::resolve` (T010) |
| `scripts/dev/test-env.sh`, `scripts/tests/test-env.test.sh` | tests run inside a session do not see its two new variables (review A round 1, A5) |
| `.specify/feature.json` | the feature under work |

Named and not changed: `contracts/command.md` and `data-model.md` (references in a task), and `agent-instructions/.github/instructions/micold.instructions.md`, a file that the daemon writes in its data directory.
