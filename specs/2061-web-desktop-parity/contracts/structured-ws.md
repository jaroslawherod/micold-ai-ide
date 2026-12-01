# Contract: structured sessions over `/api/ws` (#2061 M3a)

Additions to `specs/1732-client-ws-api/contracts/ws-protocol.md` and to contracts/terminal-ws.md.
JSON, snake_case, `type`-tagged. Each example round-trips in `client_api::messages` tests.

## Requests

```json
{"id":1,"type":"create_session","daemon":"d1","project":"p1","location":"l1","kind":{"provider":"claude_code"},"structured":true}
{"id":2,"type":"open_transcript","daemon":"d1","project":"p1","session":"s9"}
{"id":3,"type":"close_transcript","session":"s9"}
{"id":4,"type":"send_prompt","daemon":"d1","session":"s9","text":"fix the login test"}
```

- `create_session.structured` defaults to `false`. `true` with `kind: "terminal"` is refused
  `not_structured`.
- `open_transcript`, `send_prompt` and `create_session` are write requests (D1 `may_drive`);
  `open_transcript` is one because it holds a daemon stream. `close_transcript` names no daemon
  and addresses only a transcript this socket opened, else `not_found`.
- A terminal session is refused `terminal_not_supported` by `open_transcript` and `refused`
  (`reason` from the daemon) by `send_prompt`.

## Replies and pushes

```json
{"id":2,"type":"transcript_opened","session":"s9","entries":[{"seq":1,"role":"user","kind":"text","text":"hi","truncated":false}]}
{"type":"transcript_entries","session":"s9","entries":[{"seq":2,"role":"assistant","kind":"text","text":"hello","truncated":false}]}
{"type":"transcript_reset","session":"s9"}
{"id":4,"type":"ok"}
```

- `transcript_entries` is unsolicited, in `seq` order, never repeating a `seq` already sent on
  that socket for that session.
- `transcript_reset`: the daemon resent its snapshot (a lagging follower) or the relay fell behind;
  the client drops what it holds and sends `open_transcript` again.

## Permission prompts and effort (#2061 M3c)

```json
{"id":5,"type":"answer_permission","daemon":"d1","session":"s9","prompt":7,"choice":{"kind":"deny","message":"use the test db"}}
{"id":6,"type":"set_effort","daemon":"d1","session":"s9","effort":"high"}
{"id":7,"type":"set_effort","daemon":"d1","session":"s9"}
{"type":"permission_requested","session":"s9","prompt":{"id":7,"tool_use_id":"toolu_1","tool_name":"Bash","input_preview":"{\"command\":\"ls\"}","ask":{"kind":"tool"},"always_allow":"Bash(ls) in this session"}}
{"type":"permission_resolved","session":"s9","prompt":7,"tool_use_id":"toolu_1","resolution":"allowed"}
{"id":2,"type":"transcript_opened","session":"s9","entries":[],"prompts":[{"id":7,"tool_name":"ExitPlanMode","input_preview":"{}","ask":{"kind":"plan_approval","plan":"1. fix"}}]}
```

- `permission_requested` and `permission_resolved` are pushed to each socket that follows the
  session's transcript. `transcript_opened.prompts` lists the prompts pending when it opened
  (absent when none), so a socket that opens late, or re-opens, still shows them.
- A `tool_call` entry carries its `tool_use_id`; the client shows a prompt under the entry with
  the same id, and after the entries while that call is not shown.
- `ask.kind`: `tool` (choices `allow`, `always_allow` when `always_allow` is set, `deny` with an
  optional `message`), `plan_approval` (`approve_plan {accept_edits}`, `keep_planning` with an
  optional `note`), `question` (`answer {answers:[{labels, other?}]}` one per question, or
  `decline_question`).
- `answer_permission` is answered `ok` once the daemon delivered it; the first answer wins and any
  later one is `refused` with the daemon's reason. `resolution` is one of `allowed`,
  `allowed_always`, `denied`, `plan_approved`, `kept_planning`, `answered`, `declined`,
  `withdrawn` (the turn, process or session ended first).
- `set_effort` names a level (`low`, `medium`, `high`, `xhigh`, `max`, or a later one the CLI
  reports) or omits `effort` for the agent's default. A name that is not a level is refused
  `invalid_effort`; otherwise the daemon's answer is passed on. The session row carries `effort`
  (absent for the default), so every client sees the change through the feed.
- `answer_permission` and `set_effort` are write requests (D1 `may_drive`).

## Attention, usage, subagents and pictures (#2061 M3d)

```json
{"id":8,"type":"send_prompt","daemon":"d1","session":"s9","text":"what is wrong here?","images":[{"name":"shot.png","data":"iVBORw0KGgo..."}]}
{"id":8,"type":"error","code":"refused","reason":"attachment_refused","message":"notes.txt was not attached: ..."}
{"seq":9,"role":"system","kind":"status","text":"done","usage":{"input_tokens":1110,"output_tokens":5,"cost_usd":0.25}}
{"id":"s9","location_id":"l1","name":"fix","kind":"structured","state":"waiting","reachable":true,"attention":true,"agents":[{"id":"a1","agent_type":"Explore","running":true}]}
```

- `send_prompt.images` (absent when none): each picture's file name and standard base64 bytes; the
  format is read from the bytes. The orchestrator checks the daemon's limits
  (`structured::attachment`: PNG, JPEG, GIF or WebP, 3.75 MB each, 20 per prompt, 9 MiB in all)
  and refuses `attachment_refused` before anything is sent; the client checks the same limits first.
- A turn outcome (`status` entry) carries `usage` when the agent reported any: `input_tokens`
  counts cache reads and writes, `cost_usd` is the session's running total.
- The session row carries `attention: true` (the daemon's `unread`: it waited for the user while no
  window had it in view) and `agents`, its subagent runs. The web client does not report what it
  has in view, so the flag clears only when a desktop window reports it; the client leaves the
  session open in its content pane out of the attention list.
