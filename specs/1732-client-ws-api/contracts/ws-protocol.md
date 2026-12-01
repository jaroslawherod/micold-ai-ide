# Contract: `/api/ws` (#1732)

Text frames, one JSON object each. `ErrorCode` also has `project_busy` and `refused` (data-model). Binary frames from a client get `error {code: "malformed"}`; the server never
sends binary (FR-006).

## Upgrade
`GET /api/ws` with `Origin`. Foreign origin: `403`, no upgrade, logged `refused origin <origin>` at WARN. `Origin` is matched on scheme, host and port; `Origin: null` is refused. No `Origin`:
accepted for a loopback peer only. Other paths: `404`.

## Requests and replies
```json
{"id":1,"type":"list_daemons"}
{"id":1,"type":"daemons","rows":[{"id":"d1","name":"local","status":"online"}]}
{"id":2,"type":"read_session","daemon":"d1","project":"p1","session":"s1"}
{"id":2,"type":"session_content","session":"s1","entries":[{"seq":1,"role":"user","kind":"text","text":"hi"}]}
{"id":3,"type":"subscribe","since":{"epoch":77,"seq":120}}
{"id":3,"type":"subscribed","epoch":77,"seq":120}
{"type":"changes","epoch":77,"changes":[{"seq":121,"kind":"session_state","session_id":"s1","state":"idle"}]}
{"id":3,"type":"resync_needed","epoch":91,"seq":4,"reason":"epoch_changed"}
```
A reply echoes the request `id`. `subscribe` without `since` replies `subscribed` with a `snapshot`. On a resume (`since` given) and an accepted position, `subscribed` has no `snapshot`; the changes follow. After `resync_needed`
the client sends `subscribe` with no `since`. Missed changes arrive in order, each `seq` once, before any newer one.

## Heartbeat
Client `{"id":9,"type":"ping"}` every 20 s; server `{"id":9,"type":"pong"}`. Silence for 40 s: either side closes
and the client reconnects.

## Errors
`{"id":N,"type":"error","code":"unknown_type","message":"no request type 'foo'"}`; the connection stays open
(FR-008). `read_session` on a terminal session: `terminal_not_supported` (it is a structured snapshot); terminal output is
offered by `open_terminal` (#2061 FR-012, `specs/2061-web-desktop-parity/contracts/terminal-ws.md`).
A structured session's live transcript, its prompt and `create_session.structured` are in
`specs/2061-web-desktop-parity/contracts/structured-ws.md` (#2061 M3a).
Adding and forgetting projects, listing branches, creating worktrees and a location's `status` are in
`specs/2061-web-desktop-parity/contracts/projects-ws.md` (#2061 M4a).

## Close codes
Server closes 1008 after 5 consecutive malformed frames (origin is a 403, never a close), 1011 on internal failure; clients treat 1001, 1006,
1011 as reconnect-and-resume and 1008 as unreachable.
