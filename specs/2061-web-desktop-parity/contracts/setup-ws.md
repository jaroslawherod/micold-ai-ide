# Contract: a project's setup command over `/api/ws` (#2061 M6a2)

Additions to `specs/1732-client-ws-api/contracts/ws-protocol.md`. JSON, snake_case, `type`-tagged.
The daemon side is feature 1289's contract C1 and C2 (`ProjectSetupSet`, `SetupRun`, `SetupStop`,
`SetupOutputWatch`, `SetupChanged`, `SetupOutput`); the orchestrator relays them.

## Requests

```json
{"id":1,"type":"get_project_setup","daemon":"d1","project":"d1:p"}
{"id":2,"type":"set_project_setup","daemon":"d1","project":"d1:p","command":"mise install"}
{"id":3,"type":"run_setup","daemon":"d1","project":"d1:p","location":"d1:p#feat-x"}
{"id":4,"type":"stop_setup","daemon":"d1","project":"d1:p","location":"d1:p#feat-x"}
{"id":5,"type":"open_setup","daemon":"d1","project":"d1:p","location":"d1:p#feat-x"}
{"id":6,"type":"close_setup","location":"d1:p#feat-x"}
```

- `get_project_setup` is a read; the rest are writes (D1 `may_drive`: a daemon not seen is
  `refused` `not_permitted`, nothing changes). `close_setup` names no daemon: it closes a follow
  this socket opened, else `not_found`; no reply on success.
- `set_project_setup`: the command is trimmed; absent or blank clears it. The orchestrator keeps
  the text it was given in its store (table `project_setup`, migration 0005, keyed by daemon and
  project id; in memory when it runs without a store), then sends `ProjectSetupSet`; a timeout
  leaves it kept, sent again by the next run. A clear is sent first and forgotten once the daemon
  took it. It outlives an orchestrator and a daemon restart
  (#2061 M6a2b T219); `forget_project` and `forget_daemon` drop what is kept for them. A run or a
  `create_worktree` sends it again first only when it keeps one (never a clear): the daemon's own
  command stands otherwise. Answered `project_setup` (the command the orchestrator keeps).
- `run_setup` without a command is `refused` `invalid_input`; while a run is in progress at the
  location `busy`; an unknown project or location `not_found`. `stop_setup` with nothing running is
  `not_found`. A location id is the project's id, `#`, the worktree's directory (empty for the
  project folder).
- `open_setup` starts a `SetupOutputWatch` from line 0 on a conversation of the orchestrator's own;
  one follow per location per socket (a second replaces the first).

## Replies and pushes

```json
{"id":1,"type":"project_setup","command":"mise install"}
{"id":5,"type":"setup_opened","location":"d1:p#feat-x","run":{"id":4,"command":"mise install","state":"failed","reason":"Exited with status 3.","started_at":100,"ended_at":107,"output_lines":5},"first_line":0,"lines":["..."],"dropped":0}
{"type":"setup_changed","location":"d1:p#feat-x","run":{"id":5,"command":"mise install","state":"running","started_at":120,"output_lines":0}}
{"type":"setup_output","location":"d1:p#feat-x","run":5,"first_line":0,"lines":["$ mise install"],"dropped":0}
```

- `project_setup.command` is absent when there is none; `setup_opened.run` and `setup_changed.run`
  are absent when the location has no record.
- `state` is `running`, `succeeded`, `failed`, `stopped` or `interrupted`; `reason` (the daemon's
  closing line, also the last line of the output) is absent while it runs.
- `setup_opened.lines` is everything the daemon keeps from `first_line` (`dropped` earlier lines are
  gone); `setup_output` batches follow in order, one per daemon batch (at most every 250 ms). A
  `first_line` past the end of the lines held means lines were lost. A push for a run other than the
  one held starts that run's output again.
- A lost daemon conversation (or a socket that does not read for 10 s) ends the relay with one
  `{"type":"setup_reset","location":"d1:p#feat-x"}`; the client drops the follow and opens it
  again, as for `transcript_reset`. A lost client socket needs no push: it reconnects and opens.
- Daemon version coupling: `open_setup` relies on the daemon answering a `SetupOutputWatch` first
  with `SetupChanged` (`run` absent without a record). An older daemon that does not send it leaves
  `open_setup` waiting for it; the orchestrator and its daemons are updated together.
