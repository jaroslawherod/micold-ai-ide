# Quickstart: check the feature

1. **End to end**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test command_e2e`.
2. **Real programs**: install the versions that `packaging/sandbox/Containerfile` pins and run the ignored suite; it fails when no test ran. CI does this in `test-extras`.

   ```sh
   npm install -g --prefix /tmp/clis @anthropic-ai/claude-code@<CLAUDE_CODE_VERSION> @github/copilot@<COPILOT_CLI_VERSION>
   MICOLD_REAL_CLI_DIR=/tmp/clis/bin scripts/dev/build-lock.sh cargo nextest run -p micold-orchestrator --test command_real_cli --run-ignored only --no-tests fail
   ```

3. **By hand**, in a Claude Code session of the local stack:
   - Ask: "with the micold command, print only the names of the tools". The command runs without a question.
   - `micold call whoami` equals the answer of the MCP tool `whoami`.
   - `micold call delete_worktree '{"worktree":"<one>"}'` in a worker's session: the dialog appears; Deny ends with status 1.
   - In a coordinator's session, `micold call close_unit '{"unit":"x"}'` ends with status 1 and code `mcp_only`.
   - In a regular terminal, `micold tools` ends with status 1 and "not connected".
