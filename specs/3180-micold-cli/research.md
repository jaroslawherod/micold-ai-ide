# Research: the `micold` command line

R5 and R6 were measured on 2026-12-29 with Claude Code 2.1.358 and GitHub Copilot CLI 1.0.80 (the versions `packaging/sandbox/Containerfile` pins), each run
with `-p` in an empty home directory against a small local stand-in for the model and an MCP server named `micold`.

## R1. What the command is

**Decision**: a script `<data>/bin/micold` (`exec '<daemon>' agent-tools "$@"`), written beside `gh`, that starts a mode of the daemon binary.

**Why**: `with_gh_shim_path` already puts `<data>/bin` first on the `PATH` of every spawn, in the local stack and in pods, and `script_file::write` replaces the file by
rename. The daemon binary is in every image. `gh-token`, `git-credential` and `status-line` are such modes already.

**Rejected**: a binary of its own (a new artefact in three images and the release); a `curl` and `jq` script (both may be missing, and the credential would
be in `curl`'s arguments).

## R2. How the command finds the session

**Decision**: the launch of a bound session sets `MICOLD_TOOLS_BINDING` to the path of its binding file. The command reads `mcpServers.micold` there and nothing else.

**Why**: the path is not a secret; the file is owner-only and is rewritten at each start with the current port and credential, so a restarted or resumed session
works again, and a shell left over from before reads the new file of the same session. `ToolServer::revoke` deletes the file when the session is removed or starts
unbound: the command then says that the session is not connected. Names that begin with `MICOLD_` are already reserved, so configuration cannot set it. The daemon removes it from its own
environment at its start, beside `SESSION_CWD_VAR`, so a daemon started inside a session does not pass it on.

**Rejected**: the credential in a variable (FR-011); finding the file by the working directory (two sessions can share one).

## R3. How the server knows a command call

**Decision**: a second route, `POST /command`, on the same listener with the same credential. The command derives it from the binding's URL.

**Why**: FR-013 must hold whatever the command line looks like, so the decision is the server's, on the tool name it received. MCP requests do not change.

**Limit**: a process of the session can read the binding and call `/mcp` itself. It can do so today (spec, Assumptions); the feature adds nothing to that.

**Rejected**: refusing in the command itself (another program of the session could post to the route); a header (the shared HTTP reader keeps only two headers).

## R4. Always-ask rules

**Decision**: use the `Rules` that `HookReceiver::coordinator_rules` holds for the session, which its settings file is written from. A rule covers a tool when its
name part (the text before a `(`) is `mcp__micold`, or matches `mcp__micold__<tool>` with `*` for any text. A covered tool that shows no dialog on the path the call takes is refused as `mcp_only`: a tool not in `DIALOG_TOOLS`, or a
coordinator's `delete_worktree` when there is a gateway (`coordinator_route` in `platform/mcp/tools.rs` sends it to the orchestrator before `ask_user`).
The map is filled only by `start_coordinator_session`; when it holds nothing for a coordinator's session (resumed after a daemon restart), the rules are
resolved again from the daemon configuration, so the command does not open up.

**Rejected**: a dialog for that call (it would change the MCP call, FR-017).

**Why**: one source, so the command and the settings file cannot disagree, also when the configuration sets another list. A rule with a condition in
parentheses counts for the whole tool: refusing too much only sends the agent to MCP. The permission mode is not read (spec, Clarifications).

**Note**: an unknown tool name is never `mcp_only`; it gets the answer for an unknown tool.

## R5. Permission without a question

**Decision**: Claude Code gets `Bash(micold:*)` as one more value of `--allowedTools`; Copilot gets `--allow-tool shell(micold:*)`.

| Command line | Claude Code | Copilot |
|---|---|---|
| `micold tools`, without the new permission | refused: "This command requires approval" | refused: "Permission denied" |
| `micold tools` | runs | runs |
| `micold` alone | not measured | runs |
| `micold … \| head`, `micold … \| jq` | runs | runs (`head`) |
| `micold call x '{"text":"it is $HOME, a \"q\""}'`, also with a line break or `'\''` | runs | runs |
| `micold call x - < in.json` | runs | runs |
| `micold call x - <<'EOF'` with JSON that begins with `{"` | asks: "A quote after an opening brace in this command can't be checked" | runs |

So the usage text and the text for the agent show the inputs as one quoted argument, and `- < file` for long ones; the guide names the heredoc case. It is the
CLI's own check of the shell line and holds for every allowed command.

Claude Code's shell passes the session's environment and `PATH` on; Copilot's too (the variable arrived in every run).

## R6. Telling the agent

**Decision**: Claude Code gets the text at the end of its one `--append-system-prompt`. Copilot gets `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` with
`<data>/agent-instructions` appended to a value the user has, and the file `.github/instructions/micold.instructions.md` there with `applyTo: "**"`.

**Why, measured**: the server's `instructions` reach Claude Code, but it connects to servers in the background, so they may come after the first turn, and Copilot
leaves them out of the prompt unless started with `--allow-all-mcp-server-instructions`, which would let in those of the user's other servers too. In Copilot's
directory only `.github/instructions/*.instructions.md` was read; `AGENTS.md` was not. The appended system prompt was in the first request of Claude Code.

**Rejected**: the MCP `instructions` (above); a file in the worktree (it is the user's).

**Decision, length**: when the system prompt with the text would be longer than one argument may be (`MAX_ARGUMENT_BYTES`), the session starts without the text
and keeps the permission and the variable (FR-017).

**Rejected**: refusing the start, which would refuse a session that starts today.

## R7. Real programs in CI

**Decision**: a Rust test with the real daemon and both real programs against `micold_e2e::sessions::fake_model`. Copilot runs with `COPILOT_OFFLINE=true` and
`COPILOT_PROVIDER_BASE_URL`, type `anthropic`, model `claude-sonnet-4.5`: it needs no account then, and talked to the same stand-in as Claude Code in the measurements.

**Why**: FR-020 asks for the real Claude Code and allows a recorded run for Copilot. With its own model provider setting Copilot is automated the same
way, so nothing is left to report as not run. `-p` cannot ask, so a missing permission shows as a refused tool call, which the control run asserts.

**Rejected**: `scripts/checks/flow-plugin-smoke.sh` (it starts `claude` itself, not as the daemon does, and runs only when images change).

## R8. Waiting and unknown outcomes

**Decision**: connecting may take 5 s; a list or description 5 s more; a call's answer 120 s, `TOOL_TIMEOUT_MS`. Before the request is fully sent, a failure is
`not_connected` or an error of the input; after that, for a call, no complete answer is `outcome_unknown`. Nothing is repeated.

**Why**: Claude Code's shell also ends a command after 2 minutes unless told otherwise. A dialog takes at most 60 s, so no limit has to be raised. The spec's 10 s for an
unreachable server holds. A stopped command closes its connection, which the server already treats as an MCP client that gave up (`until_answered`).

## R9. A session that stops itself

`handle_connection` runs a deferred operation when the peer closed its side, or after 2 s. The command keeps the connection until its output is flushed and then
exits, so the result is printed first.
