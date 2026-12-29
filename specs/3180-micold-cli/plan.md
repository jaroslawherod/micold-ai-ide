# Implementation Plan: Let agents use Micold's tools from a `micold` command line

**Branch**: `claude/project-thread-ywf7eq` | **Date**: 2026-12-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/3180-micold-cli/spec.md`

## Summary

`micold` is a script beside Micold's `gh` that starts a new helper mode of the daemon binary. The helper reads the session's existing binding file, posts one
JSON-RPC message to a second route of the same tool server and prints the structured result. The route marks the call as a command call, so the server, not
the command line, refuses MCP-only tools; everything else is the code path of an MCP call. The launch adds one permission (`micold` in the shell), one
variable (where the binding file is) and at most 120 words for the agent. Decisions, measurements and rejected alternatives: [research.md](research.md).

## Technical Context

**Language/Version**: Rust stable (workspace toolchain); `sh` for the script

**Primary Dependencies**: existing crates only

**Storage**: none new; the per-session binding file (`<data>/mcp/<session>.json`, owner-only) is read, not changed

**Testing**: `cargo test` in `micold-core`, `micold-daemon` and `micold-orchestrator`; the real `claude` and `copilot` against `micold_e2e`'s fake model in CI

**Target Platform**: Linux daemons, in the local stack and in pods

**Project Type**: daemon helper command

**Performance Goals**: at most 0.5 s more than the MCP call (SC-006)

**Constraints**: no credential in arguments, environment, output or logs; no proxy between command and server; the wait for an answer is 120 s

**Scale/Scope**: one build milestone, one PR

## Constitution Check

Checked before research and again after design.

- [x] **I. Test-First**: each unit below has its tests first; the end-to-end test runs a real orchestrator, the real `micold-daemon` process and a session
  process; the real `claude` and `copilot` prove the permission.
- [x] **II. Multi-Session**: the binding file is per session and names the caller; no new shared state except whether the command could be written.
- [x] **III. Worktree Integration**: a command call is a call of the application's own tool server, which the exception names; no `git` is run.
- [x] **IV. Kubernetes Runtime, User-Owned Data**: loopback only; nothing leaves the cluster.
- [x] **V. Rust Core**: parsing, rule matching and texts are pure functions in `micold-core`; the client is untouched.
- [x] **VI. Linux Daemons, Web Client Reach**: no client change.
- [x] **VII. Documentation**: the user guide changes in the same PR.
- [x] **VIII. UI Foundation**: no UI. `ui-design` does not apply: no path under `apps/client/src`.

## Design

What the command accepts, prints and exits with, the route, the new refusal codes and the launch additions are in [contracts/command.md](contracts/command.md).

1. **Command, pure part** (`micold-core`, new `platform/mcp/command.rs`): parse the arguments, the usage text, the list and description documents made from a
   `tools/list` result, the reading of a JSON-RPC answer into output and exit status, and the text for the agent.
2. **Always-ask rules** (`micold-core`): `Rules::always_asks(tool)` in `coordination/coordinator_permissions.rs` matches the `ask` rules as research R4 says;
   `tools.rs` gets `DIALOG_TOOLS`, the five tools with a dialog, and a test that `CONFIRMING_TOOLS` is those five and the two issue tools;
   `errors.rs` gets the rows `mcp_only`, `not_connected` and `outcome_unknown`.
3. **Command, process** (`micold-daemon`, new `platform/mcp/command.rs`, mode `agent-tools` in `platform/cli.rs`): read the binding, post over a plain
   `TcpStream`, keep the connection open until the output is written, exit. The URL parsing and request head of `sessions/status_relay.rs` `post` move to one
   shared helper that both use.
4. **Route** (`platform/mcp/server.rs`): `POST /command` beside `/mcp`, with the same credential, limits and hang-up handling, always with the terminal scope,
   so the prompt tool is unknown there. `tools/call` goes to a new `tools::call_by_command`, which refuses an MCP-only tool and logs that as other refusals
   are, and otherwise calls `tools::call`.
5. **Rules in force** (`sessions/hooks.rs`): `HookReceiver::always_asks(session, tool)` reads the `coordinator_rules` map that the session's settings file is
   written from.
6. **Launch** (`platform/state.rs`): the script is written with `gh` (`access/gh_shim.rs` keeps its own content; `with_gh_shim_path` writes both and records
   whether `micold` is there). `ai_cli_extra` computes the binding first; for a bound session with the command in place it adds the permission, the variable
   and the text ([contract](contracts/command.md#launch)). The arguments keep their order: the binding stays last.
7. **Providers** (`sessions/provider.rs`): `system_prompt` takes the text as a third, last part (Claude Code); Copilot gets it as an instructions directory.
8. **User guide** (`docs/user-guide/agent-tools.md`): a section *From the shell: the `micold` command* with everything FR-018 and FR-014 name, the three codes in
   *Refusal codes*, and a sentence in *Your configuration is left alone*.

FR-014 needs no code: nothing passes the AI CLI's own MCP rules to the server. Its provisional answer changes only the guide, unless jaro decides otherwise.

## Requirement to design

| Requirement | Where | Proof |
|---|---|---|
| FR-001, 011, 016, restart, own `micold`, not in place | 3, 6 | daemon tests, e2e |
| FR-002 to 009, 015 text | 1, 3, 4 | core tests over the whole catalogue, daemon tests with a raw server for time-outs, 401, 413 and a cut answer |
| FR-010, 013, SC-004 | 2, 4, 5 | daemon tests that make each call both ways and compare answers, dialogs and log lines |
| FR-012, 015, 020 | 6, 7 | binding tests; `command_real_cli` with both real programs, each with a control run without the permission |
| FR-017 | 4, 6 | existing suites; only the expected launch arguments of a bound session change |
| FR-018 | 8 | the documentation checks of CI |
| FR-019, SC-002, 005, 006 | all | `command_e2e` |

## Tests

- **`crates/micold-orchestrator/tests/command_e2e.rs`** (new target): `Orchestrator` and the real daemon process (`tests/support/daemon_process.rs`, which gets a
  way to set `PATH`), linked over the socket. The stand-in `claude` is a script that finds `micold` by name and runs it, so list, call, one role refusal, one confirmed
  and one unanswered deletion (answered over `/api/ws`), an MCP-only tool in a coordinator's session and a session of a CLI that is not connected are made by the
  session's own process. The test makes the matching MCP call with the binding and compares. It also reads `/proc/*/cmdline` and `environ`, the output and
  the daemon's log for the credential, and measures SC-002 and SC-006.
- **`crates/micold-orchestrator/tests/command_real_cli.rs`** (new target, ignored unless `MICOLD_REAL_CLI_DIR` is set, and then a missing program fails): the same daemon
  starts a session whose `claude` or `copilot` is a script that adds only a first prompt and the address of the fake model and runs the real program with every
  argument Micold gave. The recorded model requests must hold the command's result and the text for the agent (research R5, R6). CI installs the
  two versions that `packaging/sandbox/Containerfile` pins and runs it in the job `test-extras`.
- Unit and daemon tests as in the table. The 60 s wait runs on tokio's paused clock, as in `mcp_confirmations.rs`; the e2e waits it once.

## Project Structure

### Documentation (this feature)

```text
specs/3180-micold-cli/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/command.md
└── tasks.md             # tasks unit
```

### Source Code (repository root)

```text
crates/micold-core/src/platform/mcp/{command.rs (new), mod.rs, tools.rs, errors.rs, binding.rs}
crates/micold-core/src/coordination/coordinator_permissions.rs
crates/micold-core/src/sessions/provider.rs
crates/micold-daemon/src/platform/mcp/{command.rs (new), mod.rs, server.rs, tools.rs}
crates/micold-daemon/src/platform/{cli.rs, state.rs}
crates/micold-daemon/src/access/gh_shim.rs
crates/micold-daemon/src/sessions/{hooks.rs, status_relay.rs}
crates/micold-daemon/tests/{mcp_binding_spawn.rs, mcp/mcp_command.rs (new), mcp/main.rs}
crates/micold-orchestrator/{Cargo.toml, tests/command_e2e.rs (new), tests/command_real_cli.rs (new), tests/support/daemon_process.rs}
.github/workflows/ci.yml
docs/user-guide/agent-tools.md
```

**Structure Decision**: the command is a mode of the daemon binary, not a crate or a binary of its own: every image and the local stack already hold that
binary, as for `gh-token` and `git-credential`.

## Complexity Tracking

None.
