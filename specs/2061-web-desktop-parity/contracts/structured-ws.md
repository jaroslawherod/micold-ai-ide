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
