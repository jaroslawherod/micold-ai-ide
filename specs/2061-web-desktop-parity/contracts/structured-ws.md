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
- BUG-2216: `send_prompt` to a structured session that no process hosts (every session after a
  restart of the daemon) resumes it and then delivers the prompt; the reply waits for the start
  (up to 30 s). A refused prompt's `reason` says why: `session_not_started` (the resume failed; the
  session row's `start_failure` says why), `start_blocked` (another session runs in the location),
  `session_not_running` (a start or crash restart is in flight), `turn_in_progress`,
  `blank_prompt`, `app_handled`, `needs_terminal`.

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

## Raw events (#2061 M6c3b, T266)

```json
{"id":2,"type":"open_transcript","daemon":"d1","project":"p1","session":"s9","raw":true}
{"type":"transcript_entries","session":"s9","entries":[{"seq":3,"role":"assistant","kind":"thinking","text":"hm","truncated":false},{"seq":4,"role":"system","kind":"raw","text":"{}","truncated":false}]}
```

- `raw` (on `open_transcript` and `read_session`) defaults to `false` and is sent only when `true`.
  With it the entries also hold the model's thinking (`kind: "thinking"`) and each line the CLI
  wrote that no other entry shows, as written (`kind: "raw"`): the session start (`system` `init`),
  compaction and reset markers, unknown event types and unknown content blocks. Status changes and
  control answers are never sent, as on the desktop: an `initialize` answer carries the signed-in
  account. Partial-message deltas are never sent: the full message follows them. A line
  that is not JSON is a `status` entry with or without `raw`.
- Entries are numbered within what the request shows, so a client that turns `raw` on or off opens
  the transcript again rather than merging the two. A raw open's `transcript_opened`, and its
  relay's `transcript_entries` and `transcript_reset`, carry `"raw":true`. The client takes only
  the `transcript_opened` answering its current open, holds the `raw` that answer says (absent:
  `false`, an orchestrator that ignored the option), and takes only pushes and resets whose `raw`
  matches: what an earlier relay still had in flight is numbered otherwise.
- With `raw`, a user or assistant message without blocks is its line, as is an assistant message
  with an `error` and nothing else shown; empty thinking (a signature only) shows nothing.
- No daemon wire change: the daemon already sends every event with its CLI line.
- The run fields of *Subagent runs* (below: `parent_tool_use_id`, a result's `tool_use_id`,
  `turn_end`) apply with `raw` too: a `thinking` or `raw` entry from a subagent's message carries
  its run's `parent_tool_use_id`. A whole-line `raw` entry that is not a message (`init`,
  compaction and reset markers, unknown event types) carries none. A `control_response` line that
  failed to parse is left out like a parsed one.

## The newest entries first (#3522)

```json
{"id":2,"type":"open_transcript","daemon":"d1","project":"p1","session":"s9","tail":200,"from":41}
{"id":2,"type":"transcript_opened","session":"s9","entries":[],"earlier":{"entries":2800,"tool_calls":900,"subagents":3,"usage":{"input_tokens":1200,"output_tokens":300,"cost_usd":0.5},"sent":[]}}
```

- `tail` asks for the newest `tail` entries of the main agent, with the subagent entries among them;
  `from` adds every entry from that `seq` on. Without `tail`, all entries are sent.
- The cut moves back so that no subagent entry comes without the call that started it, and no tool
  result without its call. `seq` numbers are those of the whole transcript.
- `earlier` is absent when nothing was left out. `entries` counts the main agent's entries left out;
  `tool_calls`, `subagents` and `usage` add to a view's totals; `sent` holds the user's own messages,
  for the input history.
- A client gets older entries by opening again with a larger `tail`.
- A daemon sends a long history in several `StructuredEvents` messages, each but the last with
  `more: true`; the orchestrator answers once it has them all.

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
- Subagent runs (#2061 M6c3c): a transcript entry carries `parent_tool_use_id` when it belongs to a
  subagent run (the id of the agent tool call that started the run; absent for the main agent), a
  `tool_result` entry carries `tool_use_id` (the call it answers), and `turn_end: true` is set on a
  turn outcome only (absent otherwise).

```json
{"seq":12,"role":"assistant","kind":"text","text":"found it","truncated":false,"parent_tool_use_id":"toolu_task1"}
{"seq":13,"role":"user","kind":"tool_result","text":"ok","truncated":false,"tool_use_id":"toolu_task1"}
{"seq":14,"role":"system","kind":"status","text":"done","truncated":false,"turn_end":true}
```

- The session row carries `attention: true` (the daemon's `unread`: it waited for the user while no
  window had it in view) and `agents`, its subagent runs. The client leaves the session open in its
  content pane out of the attention list, and tells the orchestrator what it shows (below).

## Report what is in view (#2061 M5g1)

```json
{"id":9,"type":"report_view","daemon":"d1","session":"s9"}
{"id":9,"type":"ok"}
{"id":10,"type":"report_view"}
```

- `report_view` names the session this socket's window shows with keyboard focus; both fields
  absent says nothing is in view (the window lost focus, or shows no session). It replaces the
  socket's last report. A name without the other field is `malformed`; a daemon that is not
  online is `refused`; an id that is not a session id is `not_found`.
- The orchestrator reports it to the daemon as a window of its own (`ClientMsg::WindowView`
  `{focused: true, in_view}` on a conversation it keeps open), so the daemon reads an unread
  session and counts no attention event for it while it is in view. The report ends with the
  socket, or when the next one replaces it, and the daemon forgets it with the connection. A daemon
  link that drops ends it: the client reports again when the daemon is back online. The
  conversation's `Hello` build is `orchestrator-view`: the daemon counts its report as in view but
  never sends it a reveal or a Session error notice.
- A write request (D1 `may_drive`): a viewer cannot read a session by reporting it.
