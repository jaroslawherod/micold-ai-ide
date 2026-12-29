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
- [x] **IX. Standard, Domain-Named Layout**: new files go in existing `platform` and `sessions` folders. Rule 1: the command and its route only translate; the call is
  the one `tools::call` of the MCP tools. Rule 4: `platform` gets no new import of a domain, so `scripts/checks/platform-imports.baseline` does not change. The
  rules in force are reached through methods of `DaemonState` and `HookReceiver`, which `state.rs` imports today; the shared HTTP client helper lives in
  `platform` and `sessions/status_relay.rs` imports it, not the other way round.

## Design

What the command accepts, prints and exits with, the route, the new refusal codes and the launch additions are in [contracts/command.md](contracts/command.md).

1. **Command, pure part** (`micold-core`, new `platform/mcp/command.rs`): parse the arguments, the usage text, the list and description documents made from a
   `tools/list` result, the reading of a JSON-RPC answer into output and exit status, and the text for the agent.
2. **Always-ask rules** (`micold-core`): `Rules::always_asks(tool)` in `coordination/coordinator_permissions.rs` matches the `ask` rules as research R4 says;
   `tools.rs` gets `DIALOG_TOOLS`, the five tools with a dialog, and a test that `CONFIRMING_TOOLS` is those five and the two issue tools;
   `errors.rs` gets the rows `mcp_only`, `not_connected` and `outcome_unknown`, and `OpError` an optional `next: Option<String>`, `None` in every constructor and
   set by `with_next`. `tool_failure` writes it in place of the row's `next` when it is there; only `mcp_only` sets it.
3. **Command, process** (`micold-daemon`, new `platform/mcp/command.rs`, mode `agent-tools` in `platform/cli.rs`): read the binding, post over a plain
   `TcpStream`, keep the connection open until the output is written, exit. The URL parsing and request head of `sessions/status_relay.rs` `post` move to
   `platform/http.rs` as one blocking client helper that both use; the time limits stay with each caller.
4. **Route** (`platform/mcp/server.rs`): `POST /command` beside `/mcp`, with the same credential, limits and hang-up handling, always with the terminal scope,
   so the prompt tool is unknown there. `tools/call` goes to a new `tools::call_by_command`, which refuses an MCP-only tool and logs that as other refusals
   are, and otherwise calls `tools::call`.
5. **Rules in force** (`sessions/hooks.rs`): `HookReceiver::always_asks(session, tool)` reads the `coordinator_rules` map that the session's settings file is
   written from, and answers nothing when the map has no entry. A `DaemonState` method in `platform/state.rs` then resolves a coordinator's rules again from the
   daemon configuration, by the one resolution that `start_coordinator_session` uses, so `platform` gets no new import. `tools::call_by_command` treats a
   coordinator's `delete_worktree` with a gateway as a tool without a dialog (research R4).
6. **Launch** (`platform/state.rs`): `with_gh_shim_path` writes the script beside `gh` (the daemon's `platform/mcp/command.rs` holds its content and writes it with
   `platform/script_file.rs`; `access/gh_shim.rs` does not change) and records whether it is there. For a bound session with the command in place `ai_cli_extra`
   adds the permission, the variable and the text ([contract](contracts/command.md#launch)). The arguments keep their order: the binding stays last.
   **Length**: the check of the instructions of a worker with a flow stays where it is, on the system prompt without the text and before the binding file is
   written, so what is refused today is refused in the same way and nothing else is. After the binding the text is added only if the system prompt with it has at
   most `MAX_ARGUMENT_BYTES`; otherwise the session, of any kind, starts with the permission and the variable but without the text, and one `info` line says so.
7. **Providers** (`sessions/provider.rs`): `system_prompt` takes the text as a third, last part (Claude Code); Copilot gets it as an instructions directory.
8. **User guide** (`docs/user-guide/agent-tools.md`): a section *From the shell: the `micold` command* with everything FR-018 and FR-014 name, the three codes in
   *Refusal codes*, and a sentence in *Your configuration is left alone*.

FR-014 needs no code: nothing passes the AI CLI's own MCP rules to the server. As jaro decided, the guide documents the gap.

## Requirement to design

| Requirement | Where | Proof |
|---|---|---|
| FR-001, 011, 016, restart, own `micold`, not in place | 3, 6 | daemon tests, e2e |
| FR-002 to 009, 015 text | 1, 3, 4 | core tests over the whole catalogue, daemon tests with a raw server for time-outs, 401, 413 and a cut answer |
| FR-010, 013, SC-004 | 2, 4, 5 | daemon tests that make each call both ways and compare answers, dialogs and log lines |
| FR-012, 015, 020 | 6, 7 | binding tests; `command_real_cli` with both real programs, each with a control run without the permission |
| FR-017 | 2, 4, 6 | existing suites; only the expected launch arguments of a bound session change. A core test holds the `tool_failure` JSON of every row of `REFUSALS` but the three new ones, without an override, equal to category, code, message and the row's `next`. A unit test of the length rule: a system prompt that reaches `MAX_ARGUMENT_BYTES` exactly with the text has it, one byte more leaves it out and changes nothing else |
| FR-018 | 8 | the documentation checks of CI |
| FR-019, SC-002, 005, 006 | all | `command_e2e` |

## Tests

- **`crates/micold-orchestrator/tests/command_e2e.rs`** (new target): `Orchestrator` and the real daemon process (`tests/support/daemon_process.rs`, which gets a
  way to set `PATH`), linked over the socket. The stand-in `claude` is a script that finds `micold` by name and runs it, so list, call, one role refusal, one confirmed
  and one unanswered deletion (answered over `/api/ws`), an MCP-only tool in a coordinator's session and a session of a CLI that is not connected are made by the
  session's own process. The test makes the matching MCP call with the binding and compares. It also reads `/proc/*/cmdline` and `environ`, the output and
  the daemon's log for the credential, and measures SC-002.
  SC-006 is a test function of its own, `a_command_call_takes_at_most_half_a_second_longer`: medians of 10 calls each way, one after the other. CI's `test` job runs it
  under coverage; if it fails only there, it moves to `NEXTEST_TIMED`, and the timed step of `test-extras` then also runs this target of `micold-orchestrator`.
- **`crates/micold-orchestrator/tests/command_real_cli.rs`** (new target): every test is `#[ignore = "needs MICOLD_REAL_CLI_DIR"]`, always,
  and panics when it runs without the variable or without its program in that directory. The same daemon
  starts a session whose `claude` or `copilot` is a script that adds only a first prompt and the address of the fake model and runs the real program with every
  argument Micold gave. The recorded model requests must hold the command's result and the text for the agent (research R5, R6). A step of
  the job `test-extras`, when `ci-plan-select.sh has-crate micold-orchestrator` says so, installs the two versions that `packaging/sandbox/Containerfile` pins
  (read from its `ARG` lines) under `$RUNNER_TEMP/clis` and runs this. `--run-ignored only` selects these tests and `--no-tests fail` makes zero selected tests an error:

  ```sh
  MICOLD_REAL_CLI_DIR="$RUNNER_TEMP/clis/bin" cargo nextest run -p micold-orchestrator --test command_real_cli --run-ignored only --no-tests fail --no-fail-fast
  ```

- That step runs only when the CI plan has Rust. A PR that only bumps a CLI pin in `packaging/sandbox/Containerfile` has `plan_rust` false and does not run
  `command_real_cli`; the new pin is checked by the next change to Rust code that selects `micold-orchestrator`, or by a full run (label `full-ci`).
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
crates/micold-daemon/src/platform/{cli.rs, http.rs, state.rs}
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
