# Contract: add a project by URL over `/api/ws` (#2081)

Extends `specs/2061-web-desktop-parity/contracts/projects-ws.md`. Each example round-trips in
`client_api::messages` tests.

```json
{"id":1,"type":"add_project","daemon":"d1","url":"https://github.com/o/r"}
{"id":2,"type":"add_project","daemon":"d1","url":"git@github.com:o/r.git"}
{"id":1,"type":"ok"}
{"id":1,"type":"error","code":"refused","reason":"invalid_url","message":"..."}
{"id":1,"type":"error","code":"refused","reason":"no_clone_root","message":"..."}
```

- Exactly one of `path`, `url` (else `bad_request`). `url` is write (`may_drive`).
- Accepted forms: `https://github.com/o/r[.git][/]`, `git@github.com:o/r[.git]`, any case,
  surrounding whitespace trimmed. Refused `invalid_url`: empty, other host, extra path, embedded
  credentials, port, query. Refused `no_clone_root` when the daemon has no `storage.clone_root`.
- The reply is `ok` as soon as the project is registered `cloning` (no waiting for git); deadline
  30 s like path add. An existing project of the same identity returns `ok` unchanged; if it is
  `failed` the clone restarts.
- Project row in snapshots and feed gains `clone`, absent when ready:

```json
{"id":"d1:p7","daemon_id":"d1","name":"r","clone":{"state":"cloning"}}
{"id":"d1:p7","daemon_id":"d1","name":"r","clone":{"state":"failed","reason":"not_found_or_no_access"}}
```

- While `clone` is present `create_worktree` and session creation are refused `not_ready`.
- `forget_project` on a cloning project cancels the clone; on any URL-added project it also
  deletes the clone directory and partials of its identity (path-added projects keep their files).
- Daemon wire: `ClientMsg::ProjectAddUrl {req, url}`; `ProjectSnapshot.clone`; `PROTOCOL_VERSION` 88.
