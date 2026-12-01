# Contract: projects and worktrees over `/api/ws` (#2061 M4a)

Additions to `specs/1732-client-ws-api/contracts/ws-protocol.md`. JSON, snake_case, `type`-tagged.
Each example round-trips in `client_api::messages` tests.

## Requests

```json
{"id":1,"type":"add_project","daemon":"d1","path":"/home/u/src/app"}
{"id":2,"type":"forget_project","daemon":"d1","project":"d1:p1"}
{"id":3,"type":"list_branches","daemon":"d1","project":"d1:p1"}
{"id":4,"type":"create_worktree","daemon":"d1","project":"d1:p1","branch":"fix-login","from":"new"}
{"id":5,"type":"create_worktree","daemon":"d1","project":"d1:p1","branch":"feature/x","from":"local"}
{"id":6,"type":"create_worktree","daemon":"d1","project":"d1:p1","branch":"feature/y","from":{"remote":"origin"}}
```

- `add_project` takes an absolute path with no `..` (else refused `invalid_path`; `.` parts and a
  trailing separator are dropped), asks the daemon whether it is a git repository root
  (`RepoRootQuery`) and adds it (`ProjectAdd`) only then; anything else is refused
  `not_a_repository`. Each of the two steps has 30 seconds, so the reply can take about a minute. The project and its
  worktrees reach every socket through the feed.
- `forget_project` removes the project from the daemon's catalog (`ProjectRemove`). No file on disk
  is touched; the sessions running in it are stopped, as the desktop did. Unknown project:
  `not_found`.
- `list_branches` is a read request: local and remote-tracking branches (`BranchList`), each with
  `blocked: true` when it is checked out somewhere and cannot back a new worktree.
- `create_worktree` creates `.claude/worktrees/<dir>` (dir from `naming::dir_name_from_branch`)
  with `WorktreeCreate`: `from: "new"` a fresh branch at HEAD, `"local"` an existing local branch,
  `{"remote": r}` a local branch tracking `r/<branch>`. A blank branch is refused
  `invalid_branch`; the daemon's own refusals (a taken name or directory, a git failure) arrive as
  `refused` with its reason. Deadline 5 minutes (setup scripts and submodules run): the reply is
  sent from a task of its own, so the socket keeps answering pings and relaying output meanwhile,
  and other replies may arrive before it. A client waits for it longer than for other requests.
  A socket has at most two in flight (a third is refused `busy`); closing the socket abandons
  their replies, not the daemon's work.
- `add_project`, `forget_project` and `create_worktree` are write requests (D1 `may_drive`).

## Replies

```json
{"id":1,"type":"ok"}
{"id":3,"type":"branches","rows":[{"name":"main","blocked":true},{"name":"feature/y","remote":"origin","blocked":false}]}
{"id":4,"type":"worktree_created","location":"d1:p1#fix-login"}
{"id":1,"type":"error","code":"refused","reason":"not_a_repository","message":"..."}
```

## Location status

A snapshot `location` gains `status`: `missing`, `locked` or `prunable` from the daemon's
`WorktreeStatus`; absent when the worktree is clean (and for the project root).

```json
{"id":"d1:p1#fix-login","project_id":"d1:p1","name":"fix-login","branch":"fix-login","is_default":false,"status":"missing"}
```
