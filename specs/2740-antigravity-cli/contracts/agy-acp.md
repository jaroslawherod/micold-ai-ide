# Contract: agy over ACP (Agent Client Protocol)

**Status: UNVERIFIED until spike T001.** Sources: the ACP spec (agentclientprotocol.com) and Orca's agy dialect (github.com/stablyai/orca, `src/main/antigravity/*`, `src/main/acp/acp-dialects/antigravity-dialect.ts`, read 2026-12-18). Every agy-specific line below is a fact from Orca, to be confirmed against a recording of the real binary; the spike corrects this file.

Transport: `agy acp`, JSON-RPC 2.0, one JSON message per line on stdin/stdout, one long-lived process, many turns. Micold is the ACP client. Pin agy >= 1.5.25 (Orca's `outdatedBelow` is 1.5.15; the -32002 behaviour is from 1.5.25); the latest version is looked up at implementation time.

## Client to agent

| Method | Use | Maps from |
|---|---|---|
| `initialize` | protocol version, client capabilities (no `fs`/`terminal`: agy uses its own tools) | session start |
| `session/new` `{cwd, mcpServers}` | new conversation (`mcpServers`: stdio entries always; http/sse only if `mcpCapabilities.http`/`sse` is advertised, T001 records it); the returned `sessionId` is stored | start |
| `session/load` `{sessionId, cwd, mcpServers}` | only if `initialize` advertises `agentCapabilities.loadSession`; otherwise a restart starts a new session with a notice. The agent replays the whole history as `session/update` before the load response: the daemon already holds the transcript, so replayed updates are suppressed (or reconciled against stored history) until the load response arrives, never appended twice. Resume after a process or daemon restart; on `-32002 "Session not found: <id>"` (agy 1.5.25) start a new session and show a notice | restart |
| `session/prompt` `{sessionId, prompt:[{type:"text"}]}` | one turn; the response carries `stopReason` | user message |
| `session/cancel` (notification) | interrupt: ends the turn with `stopReason: cancelled`; no SIGINT, no relaunch | Stop |
| `session/set_mode`, `session/set_config_option` (stable); `session/set_model` (unstable: dialect fallback only, prefer `set_config_option`) | only if `initialize` / `session/new` advertise them (T001); else model/effort apply to the next session | model, effort, mode |

Dialect rules (Orca, unverified): agy needs the model catalog before it can prompt (`needsModelList`: fetch and cache it first); a second `session/prompt` while one runs steers the active turn (`promptSteers`), so a mid-turn user message is sent as a steer; text blocks are glued into one (`gluesTextBlocks`); a prompt starting `/` gets a leading zero-width space so agy does not run it as a slash command; usage after a compaction is stale (`compactionUsageIsStale`), so cumulative usage is not subtracted across one; `logout` is never offered (shared account).

## Agent to client

| Message | Maps to |
|---|---|
| `session/update` `agent_message_chunk` | assistant text delta |
| `session/update` `agent_thought_chunk` | reasoning event if one exists, else dropped |
| `session/update` `tool_call` / `tool_call_update` (`toolCallId`, `title`, `kind`, `status` pending/in_progress/completed/failed, `rawInput`, `content`) | tool call started / result or error |
| `session/update` `plan`, `available_commands_update`, `current_mode_update` | notice / mode state; unknown variants tolerated, shown as a debug notice, never dropped |
| `session/update` `usage_update` | usage |
| `session/request_permission` `{sessionId, toolCall, options[{optionId,name,kind}]}` | the existing structured permission prompt (below); reply `{outcome:{outcome:"selected",optionId}}` or `{outcome:{outcome:"cancelled"}}` |
| elicitation form (`ask_question`) | the existing question prompt kind (`RequestKind::Question`) |
| `session/prompt` response `stopReason` | `end_turn` done; `cancelled` interrupted; `refusal`/`max_tokens`/`max_turn_requests` ended with a notice; unknown value a notice |

## Permission mapping

`request_permission` becomes `PromptCall { tool_name: toolCall.title or kind, input: toolCall.rawInput, tool_use_id: toolCallId }` opened through the same `PromptRegistry::open` as Claude's prompt tool (`crates/micold-daemon/src/permission.rs`), so the web client, replay, withdrawal and always-allow rules are reused. Allow / Always allow / Deny map to the option of kind `allow_once` / `allow_always` / `reject_once` (nearest kind if one is missing). A turn end (`session/cancel`, process exit) withdraws pending prompts through `Endings` and replies `cancelled`. `serve_prompt` itself is the MCP `tools/call` entry and is not reused: the ACP side gets a small sibling sharing `open`/`decide`.

Bypass is client-side: Micold answers each request with the `allow_once` option without opening a prompt.

## Sign-in (not ACP)

`agy login --no-browser`: prints a link (first link line, Orca's `agyLoginLink` parser); Micold shows it, the user signs in with their Google account and pastes the code or the redirect address, Micold writes `<answer>\n` to agy's stdin. Exit 0 = signed in. Deadline 300 s; cancel kills agy; a second, different link is a failure. Older agy: `agy acp --login` (version-gated fallback). A signed-out `session/new` fails with `-32000` on a managed home: surfaced as "sign-in needed" with the Sign in action.

## Home and login file

`GEMINI_HOME=<dir>` selects agy's home (legacy agy: `--gemini-dir <home> --app-data-dir <acp home>`). agy's login is a file in that home (Orca copies it, `copyAgyLoginIntoOrcaHome`); `settings.json` in the home picks the auth method (Google account). The pod points `GEMINI_HOME` at a fixed in-pod path (`structured_env` is static). The login file is copied at daemon start from the read-only Secret mount (`/etc/micold/signin`, 0o400) into that writable home, and written back to the Secret by a NEW orchestrator Secret-write path after `agy login` exits 0. Sessions share the daemon's home; each has its own ACP session id.

## Exit

A process exit while a turn is open fails the turn with the stderr tail; the session restarts with `session/load` if `loadSession` is advertised (history replay suppressed), else a new session and a notice.
