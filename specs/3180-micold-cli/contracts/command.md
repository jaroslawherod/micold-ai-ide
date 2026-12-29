# Contract: the `micold` command

## Command line

| Line | Meaning |
|---|---|
| `micold`, `micold help`, `micold --help`, `micold -h` | the usage text; needs no binding |
| `micold tools` | the list |
| `micold tools <name>` | one tool |
| `micold call <name>` | call it with no inputs |
| `micold call <name> '<JSON object>'` | call it with these inputs |
| `micold call <name> -` | the same, the JSON object read from standard input |

Anything else, an empty name, inputs that are not one JSON object, or a request over 1 MiB is `invalid_input`, found before anything is sent. Standard input is
read only for `-`.

## Output

One JSON document and a line break. On success it goes to standard output and standard error is empty; otherwise it goes to standard error and standard output is empty.

| Case | Document |
|---|---|
| list | `{"tools": [{"name": …, "description": <first sentence>}]}` in the order of the MCP offer |
| one tool | `{"name": …, "description": …, "inputSchema": …}` as the MCP offer has them |
| call | the call's `structuredContent` |
| failure | `{"error": {"category", "code", "message", "next", and the optional "confirmation", "access", "full"}}`, the MCP refusal's `structuredContent` |

The first sentence ends at the first `.`, `!` or `?` that white space or the end follows, except after `e.g` and `i.e`.
A standard output whose reader is gone is not an error of the command: it ends without a message and with the call's status. One that takes no more for another
reason, such as a full disk, is `output_not_written` with exit status 1; what was written before stays there.

## Exit status

| Status | Meaning |
|---|---|
| 0 | success, also for the usage text |
| 1 | a refusal or an error of any kind |
| 3 | `needs_confirmation` with outcome `pending`: the user can still answer |

2 is not used: shells and programs give it for wrong usage.

## Route

`POST /command` on the tool server, with the credential, body limit and JSON-RPC form of `POST /mcp`. Differences:

- `tools/list` never holds the permission prompt tool, and a call of it is answered as for an unknown tool, in every kind of session.
- `tools/call` of a tool that the session's `ask` rules cover answers `mcp_only`, unless the tool shows Micold's dialog for this caller: `adopt_worktree`,
  `delete_worktree`, `delete_session`, `interrupt_session` or `stop_session`, but not a coordinator's `delete_worktree` when the daemon has an orchestrator,
  which serves it without a dialog. Nothing is done, no dialog opens, and a tool that changes something leaves the audit line of a refusal
  (`outcome=refused_by_policy`).

## New refusal codes

| Code | Category | When | `next` |
|---|---|---|---|
| `mcp_only` | `refused_by_policy` | the user is asked about this tool before each call, which only the MCP call can do | names the call: "call the MCP tool `mcp__micold__<tool>` with the same inputs" |
| `not_connected` | `service_error` | no binding, the server cannot be reached, or it does not accept the credential (401) | use the session's MCP tools if it has them; otherwise tell the user |
| `outcome_unknown` | `service_error` | the call was sent and no complete answer came | read the target's state before calling again: the change may have been made |
| `output_not_written` | `service_error` | standard output did not take the whole result; a call was made all the same | do not repeat a call that changes something |

`not_connected` always says "this session is not connected to Micold's tools", and the reason after it. A list or description that gets no answer is `not_connected`.
Messages never hold the credential or the content of the binding file. An `mcp_only` answer carries its own `next`, which names the tool, in place of the general text of its row (`OpError::next`, plan design 2). No other refusal
sets one, so the MCP answers do not change.

## Launch

Only for a session that is bound, and only when `micold` was put in place:

| | Claude Code | GitHub Copilot |
|---|---|---|
| Permission | `Bash(micold:*)`, after `mcp__micold` in `--allowedTools` | `--allow-tool shell(micold:*)`, after `--allow-tool micold` |
| Environment | `MICOLD_TOOLS_BINDING=<binding file>` | the same, and `COPILOT_CUSTOM_INSTRUCTIONS_DIRS=[<the user's>,]<data>/agent-instructions` |
| Text | last part of `--append-system-prompt`, left out when it would not fit | `.github/instructions/micold.instructions.md` in that directory |

The entries of relayed servers follow the permission as today. A bound session without the command in place starts exactly as today.
One argument has at most 131,071 bytes (`MAX_ARGUMENT_BYTES`): if the system prompt with the text would be longer, the session starts without the text; no start
is refused for it. A CLI that is not
connected gets none of this.

## Text for the agent (at most 120 words, checked by a test)

> `micold` in your shell calls the same Micold tools as your MCP server `micold`. Use it to filter, combine or repeat calls, so that only what you need enters
> your context: `micold call list_sessions | grep -o …`. For one small call the MCP tool is as good. `micold tools` lists the tools, `micold tools <name>`
> shows one's inputs, `micold call <name> '<JSON object>'` calls it; for long inputs use `micold call <name> - < file`. The result is JSON. A refusal goes to
> standard error with exit status 1, a confirmation that is still pending with 3.
