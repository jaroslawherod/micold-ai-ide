# Contract: agy stream-json (as documented 2026-12-18)

Run: `agy --input-format stream-json --output-format stream-json [--mode default|accept-edits|auto|plan | --dangerously-skip-permissions] [--model M] [--effort low..max] [--agent A] [--conversation ID]`. One process, many turns. Closing stdin ends the process after the current turn.

## Input (stdin, one JSON per line)

`{"event":"user","message":{"content":"text"}}` or `"content":[{"type":"text","text":"..."}]`. Nothing else is valid: `control_request`, `control_response` and slash commands exit the process with code 2.

## Output (stdout NDJSON, `event` field)

| event | fields used | Maps to |
|---|---|---|
| `init` | cwd, tools, permission_mode, model, agent | session-started metadata (model, mode, tool list) |
| `step_update` | conversation_id, step_index, state ACTIVE\|DONE, step_type user_input\|agent_response\|tool\|checkpoint, tool_name, text_delta, duration_seconds, usage, tool_info{name,parameters,output,error}, subagent_info | `agent_response` deltas -> assistant text; `tool` ACTIVE -> tool call started, DONE -> result/error; `user_input` echo ignored; `checkpoint` ignored; conversation_id stored |
| `result` | conversation_id, status SUCCESS\|ERROR\|CANCELED\|INTERRUPTED\|INVALID\|WAITING\|RUNNING, response, usage (cumulative) | turn end: SUCCESS done; ERROR failed; CANCELED/INTERRUPTED interrupted; WAITING/INVALID/RUNNING notice. Usage delta = cumulative minus previous |

Unknown events, fields, step types and statuses are tolerated and surfaced as a debug notice.

## stderr

Free text. Lines about denied permissions become a `PermissionDenied` notice; "authentication required" becomes `AuthRequired`; the rest is kept in the session log. Exact formats are pinned by recorded fixtures (T002).

## Exit

0 after stdin closed; 2 on unsupported input; non-zero on auth failure ("authentication required"). The adapter treats any exit while a turn is open as a failure with the stderr tail.
