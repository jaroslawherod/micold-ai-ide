# Contract: add a project by URL over `/api/ws` (#2081)

Extends `specs/2061-web-desktop-parity/contracts/projects-ws.md`. Each example round-trips in
`client_api::messages` tests.

```json
{"id":1,"type":"add_project","daemon":"d1","url":"https://github.com/o/r"}
{"id":2,"type":"add_project","daemon":"d1","url":"git@github.com:o/r.git"}
{"id":1,"type":"project_added","project":"d1:p7"}
{"id":1,"type":"error","code":"refused","reason":"invalid_url","message":"..."}
{"id":1,"type":"error","code":"refused","reason":"no_clone_root","message":"..."}
```

- Exactly one of `path`, `url` (else `bad_request`). `url` is write (`may_drive`).
- Accepted forms: `https://github.com/o/r[.git][/]`, `git@github.com:o/r[.git]`, any case,
  surrounding whitespace trimmed. Refused `invalid_url`: empty, other host, extra path, embedded
  credentials, port, query. Refused `no_clone_root` when the daemon has no `storage.clone_root`.
- The reply is `project_added` with the project id as soon as the project is registered `cloning` (no
  waiting for git); deadline 30 s like path add. Path add keeps its bare `ok` (a new reply variant,
  `ServerBody::ProjectAdded`, rather than changing `Ok`). An existing project of the same identity
  returns `project_added` with its id, unchanged; if it is `failed` the clone restarts.
- Project row in snapshots and feed gains `clone`, absent when ready:

```json
{"id":"d1:p7","daemon_id":"d1","name":"r","clone":{"state":"cloning","repo":"o/r"}}
{"id":"d1:p7","daemon_id":"d1","name":"r","clone":{"state":"failed","repo":"o/r","reason":"not_found_or_no_access"}}
```

- While `clone` is present `create_worktree` and session creation are refused `not_ready`.
- `create_worktree` and `create_session` are refused `not_ready` by the orchestrator directory
  (`DaemonDirectory::worktree` / session start, `crates/micold-daemon/src/orchestrator/directory.rs`)
  from the project's `clone` field before any daemon call; the daemon re-checks.
- `forget_project` on a cloning project cancels the clone; on any URL-added project it also
  deletes the clone directory and partials of its identity (path-added projects keep their files).
- Daemon wire: `ClientMsg::ProjectAddUrl {req, url}`; `ProjectSnapshot.clone`; `PROTOCOL_VERSION` 89 (`protocol/version.rs`).
