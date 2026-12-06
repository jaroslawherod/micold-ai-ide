# Contract: `/api/ws` session control and terminal stream (#2061 M1)

Extends `specs/1732-client-ws-api/contracts/ws-protocol.md` (amended in the same change, FR-011,
FR-012): text frames, one JSON object each, replies echo `id`. Rust types in
`crates/micold-core/src/client_api/messages.rs` are the one definition; the JSON schema and
`packages/protocol/src/generated/client-api.ts` are generated from them (`scripts/api-types.sh`).

## Amendment to 1732

`read_session` on a terminal session still answers `terminal_not_supported` (it is a structured
snapshot). Terminal output is offered by `open_terminal` below; the sentence "terminal output is
not offered on this API" is removed from the 1732 contract.

## Session control

```json
{"id":1,"type":"list_providers","daemon":"d1"}
{"id":1,"type":"providers","rows":["claude_code","codex"]}
{"id":2,"type":"create_session","daemon":"d1","project":"p1","location":"l1","kind":{"provider":"claude_code"}}
{"id":2,"type":"create_session","daemon":"d1","project":"p1","location":"l1","kind":"terminal"}
{"id":2,"type":"session_created","session":"s9"}
{"id":3,"type":"end_session","daemon":"d1","session":"s9"}
{"id":3,"type":"ok"}
{"id":4,"type":"rename_session","daemon":"d1","session":"s9","name":"fix login"}
{"id":4,"type":"ok"}
```

- `create_session` replies after the daemon created and started it; the feed's `upsert` of the
  session follows on every subscribed socket (FR-002).
- `end_session` kills the process and deletes the record; an already ended or unknown session
  answers `ok` (Edge *Failure*). The feed sends `remove`.
- `rename_session` with `name: null` or `""` clears the display name (back to the label).
- Daemon refusals: `error {code: "refused", reason: "<daemon ErrorKind, snake_case>", message}`.
  The client translates `reason`; `message` is detail only.

## Terminal stream

```json
{"id":5,"type":"open_terminal","daemon":"d1","session":"s9","from":{"epoch":3,"pos":1200}}
{"id":5,"type":"terminal_opened","session":"s9","epoch":3,"start":0,"pos":1200}
{"type":"terminal_output","session":"s9","epoch":3,"pos":1200,"data":"aGVsbG8NCg=="}
{"type":"terminal_gap","session":"s9","epoch":3,"from":1200,"to":5000}
{"type":"terminal_reset","session":"s9","epoch":4,"pos":0}
{"type":"terminal_ended","session":"s9","exit_status":0}
{"id":6,"type":"terminal_input","session":"s9","serial":17,"data":"ZWNobyBoaQ0="}
{"id":7,"type":"terminal_resize","session":"s9","cols":120,"rows":40}
{"id":8,"type":"close_terminal","session":"s9"}
```

- `from` absent: replay from the oldest retained byte, then live. `from` present, same epoch:
  output from `pos`; if `pos` is no longer retained, `terminal_gap {from: pos, to: start}` first.
  Other epoch: `terminal_reset` then replay of the current epoch.
- Every `terminal_output` has `pos` = the stream position of its first byte; consecutive outputs of
  one session on one socket are contiguous unless a `terminal_gap` or `terminal_reset` sits between
  them (FR-012, SC-004). This holds when the orchestrator's own relay falls behind the daemon: it
  reopens the log from the position it reached, so lost output comes back as replay or
  `terminal_gap`, never as silence (#2192, bugs/BUG-2192.md).
- `terminal_input`, `terminal_resize`, `close_terminal` are fire-and-forget: no reply on success;
  an `error` (with `id`) on refusal. Input to an ended session, or after the daemon's link went:
  `error {code: "refused", reason: "session_ended"}`; input while 256 earlier inputs still wait for
  the daemon: `reason: "busy"` (M3e).
- A supervised restart of the session's process (a crash the daemon restarts) is not an end: the
  open stream gets `terminal_reset` on the new process's epoch, then its output (M3e, T061).
- Unsolicited output stops on `close_terminal`, on `end_session`, and when the socket closes.
- `data` is standard base64 of raw bytes. Max 64 KiB of decoded bytes per `terminal_output`.

## New error codes

`refused` (existing) gains an optional `reason`. New: none.

## Authorization

Every request above except `list_providers` is `Access::Write`; the orchestrator calls
`authz::may_drive` before forwarding it (research R8). `list_providers` is `Access::Read`.
