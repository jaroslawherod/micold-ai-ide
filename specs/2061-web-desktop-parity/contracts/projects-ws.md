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

## GitHub (M4c1)

```json
{"id":7,"type":"list_issues","daemon":"d1","project":"d1:p1"}
{"id":8,"type":"list_issues","daemon":"d1","project":"d1:p1","search":"login"}
{"id":9,"type":"review_status","daemon":"d1","project":"d1:p1"}
```

- Both are read requests, answered by the owning daemon with **its own machine's `gh` login**
  (decision D7): the web never sends or sees a token.
- `list_issues` without `search` is the desktop's listing (open issues, most recently updated
  first, up to 1,000; `complete: false` when more are open, so the client searches through
  GitHub); with `search` it is GitHub's first hits for open issues, in its order, always
  `complete: false`.
- `review_status` has one row per worktree with a branch: the pull request that branch is shown
  with (absent for none) and, when the directory names an issue number (`fix-12_login`), whether
  that issue is open (absent when GitHub issues are turned off or it could not be read). Pull
  request status is off in the daemon's settings by default (feature 040 FR-030): then no pull
  request is read and the reply's `pull_requests` is `false` (likewise `issues` while issues are
  off); with both off GitHub is not asked at all. A pull request failure refuses the reply; issue
  reads that all fail refuse it with their reason, a single unreadable issue is left out.
- Refusal reasons: `github_disabled` (issues turned off in the daemon's settings; `list_issues`
  only), `no_github_remote`, `gh_missing`, `not_signed_in`, `no_access`, `offline`,
  `rate_limited`, `timed_out`, `github_unavailable` (pull requests cannot be read at all),
  `github_failed`. Deadline 30 seconds.

```json
{"id":7,"type":"issues","issues":[{"number":12,"title":"Login fails","labels":["bug"],"updated_at":"2026-12-01T10:00:00Z","author":"octo"}],"total_open":40,"complete":false}
{"id":9,"type":"review_status","rows":[{"location":"d1:p1#fix-12_login","branch":"fix/12_login","pull_request":{"number":30,"title":"Fix login","url":"https://github.com/o/r/pull/30","state":"open","checks":"passing","review":"approved","conflict":false},"issue":{"number":12,"open":true}},{"location":"d1:p1#spike","branch":"spike"}],"pull_requests":true,"issues":true}
{"id":7,"type":"error","code":"refused","reason":"gh_missing","message":"..."}
```

### Jira tickets (#2061 M4c3)

```json
{"id":10,"type":"list_tickets","daemon":"d1","project":"d1:p1"}
{"id":11,"type":"list_tickets","daemon":"d1","project":"d1:p1","search":"ABC-7"}
```

- A read request, answered by the owning daemon with the project's Jira connection saved in its
  settings and the API token in **its own machine's token file**
  (`<data_dir>/jira/<project id>.token`, decision D7). The web never sends, stores or sees a token;
  no frame carries it.
- Without `search`: the connected project's open tickets (`statusCategory != Done`), most recently
  updated first, up to the desktop's load cap; `complete: false` when more are open. With
  `search`: Jira's first hits (summary prefix, label, or a key of the project), always
  `complete: false`. Jira gives no total, so `total_open` is the number held.
- Refusal reasons: `jira_disabled` (Jira turned off in the daemon's settings), `not_connected` (no
  connection for the project), `no_token` (no token file on the daemon's machine),
  `credentials_refused` (401/403), `no_access` (400/404), `offline`, `rate_limited`, `timed_out`,
  `not_jira_cloud` (a redirect or a body that is not a Jira Cloud listing), `jira_failed`. Deadline
  30 seconds; each Jira request has 10.

```json
{"id":10,"type":"tickets","tickets":[{"key":"ABC-7","number":7,"title":"Login fails","labels":["bug"],"updated_at":"2026-12-01T10:00:00.000+0000","author":"Ada","type_name":"Bug"}],"total_open":1,"complete":true}
{"id":10,"type":"error","code":"refused","reason":"no_token","message":"..."}
```
