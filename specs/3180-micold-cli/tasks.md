---
description: "Task list for the `micold` command line"
---

# Tasks: Let agents use Micold's tools from a `micold` command line

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/command.md](contracts/command.md),
[quickstart.md](quickstart.md)

**Tests**: mandatory (constitution I). Write each test task first and see it fail before the implementation task that follows it. T017 and T018 are
acceptance tests written after the stories; T018's control run without the permission shows its failing case.

**Commands**: `scripts/dev/build-lock.sh cargo test -p <crate> <name>`; never a workspace-wide test run.

## Phase 1: Setup

None: no new crate, dependency or directory. New test files are wired by the task that creates them (`autotests = false`; `every_test_file_is_wired` checks it).

## Phase 2: Foundational

**Goal**: the pure parts every story uses.

- [x] T001 Write failing tests in `crates/micold-core/src/platform/mcp/command.rs` (new, exported in `platform/mcp/mod.rs`): every line of contracts/command.md
  "Command line" parses to its `Request` (data-model.md); anything else, an empty name, inputs that are not one JSON object or over 1 MiB are `invalid_input`;
  a JSON-RPC answer becomes `Success`, `Failure` or `Pending` with stream and exit status 0, 1, 3; the list document keeps the MCP order, holds each first
  sentence (ends at `.`, `!`, `?` before white space or the end, not after `e.g` or `i.e`) over the whole catalogue, and omits the permission prompt tool; the
  one-tool document is `name`, `description`, `inputSchema`; the usage text names exit statuses 0, 1, 3, shows inputs as one quoted argument and `- < file`,
  and one filter example; the text for the agent is the contract's and has at most 120 words
- [x] T002 Implement `crates/micold-core/src/platform/mcp/command.rs` until T001 passes
- [x] T003 [P] Write failing tests for `Rules::always_asks(tool)` in `crates/micold-core/src/coordination/coordinator_permissions.rs` (research R4: name part
  before `(` is `mcp__micold`, or matches `mcp__micold__<tool>` with `*`; built-in rules; a configured list), for `DIALOG_TOOLS` in
  `crates/micold-core/src/platform/mcp/tools.rs` (`CONFIRMING_TOOLS` is those five and `create_issue`, `comment_on_issue`), and in
  `crates/micold-core/src/platform/mcp/errors.rs` for the rows `mcp_only` (`refused_by_policy`), `not_connected` and `outcome_unknown` (`service_error`) with
  the contract's `next` texts, `OpError::with_next`, and `tool_failure` JSON of every other row of `REFUSALS` unchanged without an override
- [x] T004 Implement T003 in those three files

## Phase 3: User Story 1 - Read only the part of a result that matters (P1) MVP

**Independent test**: a session process runs a read tool through `micold` and gets the MCP call's structured result, without a permission question.

- [x] T005 [US1] Write failing daemon tests in `crates/micold-daemon/tests/mcp/mcp_command.rs` (new, `mod` in `tests/mcp/main.rs`): `POST /command` takes the
  credential, body limit and JSON-RPC form of `/mcp`; `tools/call` answers as `/mcp` does; text with quotes, line breaks and non-ASCII arrives unchanged;
  `tools/list` never holds the permission prompt tool and a call of it is the unknown-tool answer in every session kind; concurrent calls of two sessions act
  each as itself; the list and one-tool documents match the `/mcp` offer for worker and coordinator
- [x] T006 [US1] Add `POST /command` in `crates/micold-daemon/src/platform/mcp/server.rs` (same credential, limits and hang-up handling, terminal scope) with
  `tools::call_by_command` in `crates/micold-daemon/src/platform/mcp/tools.rs` calling `tools::call`
- [x] T007 [US1] Write failing tests in `crates/micold-daemon/src/platform/mcp/command.rs` (new, in `mod.rs`): script content
  `exec '<daemon>' agent-tools "$@"`; binding read from `MICOLD_TOOLS_BINDING` (`mcpServers.micold` only), URL derived to `/command`; input from an argument or
  standard input only for `-`; a large result complete; a closed standard output ends silently with the call's status; the connection stays open until output
  is flushed
- [x] T008 [US1] Implement the helper mode `agent-tools` in `crates/micold-daemon/src/platform/mcp/command.rs` and `platform/cli.rs`; move the URL parsing and
  request head of `post` in `crates/micold-daemon/src/sessions/status_relay.rs` to one blocking client helper in `crates/micold-daemon/src/platform/http.rs`
  used by both, time limits staying with each caller
- [x] T009 [US1] Write failing launch tests in `crates/micold-daemon/tests/mcp_binding_spawn.rs` and `crates/micold-core/src/sessions/provider.rs` /
  `platform/mcp/binding.rs` for contracts/command.md "Launch": permission per CLI, `MICOLD_TOOLS_BINDING`, script beside `gh`, the daemon drops the variable
  from its own environment, configuration cannot set it, restart and resume keep a working binding, a session without the command in place or without a binding
  starts exactly as today
- [x] T010 [US1] Implement T009: `with_gh_shim_path` and `ai_cli_extra` in `crates/micold-daemon/src/platform/state.rs` (flag whether the script was written,
  variable, permission), `crates/micold-core/src/platform/mcp/binding.rs`, the removal beside `SESSION_CWD_VAR` in the daemon's start

## Phase 4: User Story 2 - The same rules hold as over MCP (P1)

**Independent test**: the same refused, confirmed and changing calls by MCP and by command give the same answers, dialogs and log lines.

- [x] T011 [US2] Extend `crates/micold-daemon/tests/mcp/mcp_command.rs` with failing tests: a role rule at `block`; a dialog confirmed, denied, unanswered
  (paused clock, exit-3 `pending`, follow-up by number through either route performs once); a hang-up closes the dialog; a changing call leaves the MCP call's audit lines (one where the
  daemon serves it, none where the orchestrator does); `mcp_only` for `close_unit`, `cancel_task` and, with a peer gateway, `delete_worktree` in a coordinator's session
  (also after the rules map is emptied, as after a daemon restart) and for a configured wildcard rule, each with its `next` naming the MCP tool, no dialog,
  `outcome=refused_by_policy` logged; a worker's `delete_worktree` shows the dialog; an unknown name is never `mcp_only`; a deferred self-stop answers
  `scheduled` before the session ends
- [x] T012 [US2] Implement `HookReceiver::always_asks(session, tool)` (nothing when no rules are held) in `crates/micold-daemon/src/sessions/hooks.rs`, a
  `DaemonState` method in `crates/micold-daemon/src/platform/state.rs` that resolves the rules again when none are held (one resolution shared with
  `start_coordinator_session`) and, with the coordinator `delete_worktree` case of research R4, the refusal in
  `tools::call_by_command` in `crates/micold-daemon/src/platform/mcp/tools.rs` until T011 passes

## Phase 5: User Story 3 - Find the command and the right tool (P2)

**Independent test**: the listed tools equal the MCP offer, one tool shows its inputs, and the session's first model request holds the text.

- [x] T013 [US3] Write failing tests: `system_prompt` takes the text as a third, last part in `crates/micold-core/src/sessions/provider.rs`; in
  `crates/micold-daemon/tests/mcp_binding_spawn.rs` Copilot gets `<data>/agent-instructions/.github/instructions/micold.instructions.md` (`applyTo: "**"`) and
  `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` appended to the user's value, a session that is not connected gets no text; a unit test of the length rule in
  `crates/micold-daemon/src/platform/state.rs`: a system prompt that reaches `MAX_ARGUMENT_BYTES` exactly with the text has it, one byte more leaves it out,
  changes nothing else and logs one `info` line
- [x] T014 [US3] Implement T013 in `provider.rs` and `state.rs` (plan design 6 and 7)

## Phase 6: User Story 4 - A clear answer where the command cannot work (P3)

**Independent test**: without a binding, and with an unreachable server, the command says so with exit status 1 within 10 s.

- [x] T015 [US4] Write failing tests in `crates/micold-daemon/src/platform/mcp/command.rs` with a raw TCP server: no variable, no file, unreachable server and
  401 are `not_connected` naming "this session is not connected to Micold's tools"; connect limit 5 s, list and description 5 s more, a call 120 s; 413 and a
  refused-to-send input are input errors; a cut or missing answer after a sent call is `outcome_unknown`, never repeated; usage works without a binding; no
  message holds the credential or the binding's content
- [x] T016 [US4] Implement T015 (research R8) in `crates/micold-daemon/src/platform/mcp/command.rs` and, where the shared client helper needs it,
  `crates/micold-daemon/src/platform/http.rs`

## Phase 7: End to end and documentation

- [ ] T017 Write `crates/micold-orchestrator/tests/command_e2e.rs` (new `[[test]]` in `crates/micold-orchestrator/Cargo.toml`; set `PATH` through
  `tests/support/daemon_process.rs`) as plan.md "Tests" says: the session's own stand-in process finds `micold` by name; list, call, role refusal, confirmed
  and unanswered deletion over `/api/ws`, MCP-only tool, unconnected session, each compared with the MCP call; credential search in `/proc/*/cmdline`,
  `environ`, outputs and daemon log (SC-005); SC-002 measured; `a_command_call_takes_at_most_half_a_second_longer` (SC-006)
- [ ] T018 Write `crates/micold-orchestrator/tests/command_real_cli.rs` (new `[[test]]`; every test `#[ignore = "needs MICOLD_REAL_CLI_DIR"]`, panics without
  it) with real `claude` and `copilot` against `micold_e2e::sessions::fake_model` (research R7), bare `micold` included, each with a control run without the permission; add the step
  to the `test-extras` job in `.github/workflows/ci.yml` (versions from the `ARG` lines of `packaging/sandbox/Containerfile`, command in plan.md)
- [ ] T019 Add the section *From the shell: the `micold` command* to `docs/user-guide/agent-tools.md`: everything FR-018 and FR-014 name (with the shell rule
  that withholds the command, the heredoc case of research R5), the three codes in *Refusal codes*, a sentence in *Your configuration is left alone*, that the AI CLI's own shell limit can end a waiting command first; one sentence on the command's
  refusal where `docs/user-guide/daemon-configuration.md` describes `[coordinator] ask`

## Dependencies

T001 to T004 first (T003 is independent of T001). US1 next; US2, US3 and US4 need US1's route and helper (T006, T008, T010). T017 to T019 need all stories.
US2 to US4 are independent of each other in behaviour but share `mcp_command.rs`, `command.rs` and `state.rs`, so run them in order.

## Parallel example

T003 beside T001 and T002 (different files); T019 beside T017 and T018.

## Implementation Strategy

One milestone. The command without the always-ask refusals would be a way around them, so US1 and US2 cannot reach `main` apart. US3, US4, the end-to-end tests and the guide stay in the same milestone because the fewest PRs are
wanted and each touches the same files; the unit that builds it hands over between phases if its context fills.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — The `micold` command 🎯 MVP

- **Tasks**: T001–T019
- **Deliverable**: an agent in a connected session lists, describes and calls Micold's tools with `micold` in its shell, under the same rules as over MCP.
- **Satisfies**: US1 to US4; FR-001 to FR-020; SC-001 to SC-007
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test command_e2e`, and quickstart.md step 2
- **Depends on**: —
- **Tier**: full
