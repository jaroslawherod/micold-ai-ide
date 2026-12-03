# Contract: daemon settings over `/api/ws` (#2061 M5c)

Additions to `specs/1732-client-ws-api/contracts/ws-protocol.md`. JSON, snake_case, `type`-tagged.
Each example round-trips in `client_api::messages` tests.

## Requests

```json
{"id":1,"type":"get_settings","daemon":"d1"}
{"id":2,"type":"update_settings","daemon":"d1","pull_requests":true}
{"id":3,"type":"update_settings","daemon":"d1","github_issues":false,"jira":true,"worktree_guard":true,"notifications":false,"save_terminal_history":true}
```

- `get_settings` is a read request: the settings the daemon's `Welcome` carries, by the names below.
- `update_settings` is a write request (D1 `may_drive`). Each field is optional; an absent field is
  left as it is. It is sent as one `SettingsSet` and answered with the settings read from a fresh
  `Welcome` after the daemon's `OperationOk`, so a second client reads the same. The daemon's
  failure to save is `refused` with reason `io_failed`.
- Unknown daemon: code `not_found`; offline: `daemon_unreachable`. An `update_settings` with no field reads the settings and sends no `SettingsSet`.
- Authorization is D1's `may_drive`: a daemon the viewer sees may be driven; there is no read-only token, so a write for a daemon not seen is `refused` `not_permitted` and nothing changes.

## Replies

```json
{"id":1,"type":"settings","settings":{"pull_requests":false,"github_issues":true,"jira":false,"worktree_guard":true,"notifications":true,"save_terminal_history":false,"default_provider":"claude_code"}}
```

| Field | Daemon setting |
|---|---|
| `pull_requests` | `pr_status_enabled` |
| `github_issues` | `github_issues_enabled` |
| `jira` | `jira_enabled` |
| `worktree_guard` | `worktree_guard_enabled` |
| `notifications` | `desktop_notifications` |
| `save_terminal_history` | `save_terminal_history` |
| `default_provider` | `default_ai_cli` (read only here) |

## M5c2: Jira token and label mapping (protocol 91)

```json
{"id":4,"type":"get_jira_token","daemon":"d1","project":"d1:p1"}
{"id":5,"type":"set_jira_token","daemon":"d1","project":"d1:p1","token":"ATATT3x"}
{"id":6,"type":"set_jira_token","daemon":"d1","project":"d1:p1","token":null}
{"id":7,"type":"get_label_mapping","daemon":"d1"}
{"id":8,"type":"set_label_mapping","daemon":"d1","entries":[{"label":"bug","type":"fix"},{"label":"feature","type":"feat"}]}
```

```json
{"id":5,"type":"jira_token","saved":true}
{"id":8,"type":"label_mapping","entries":[{"label":"bug","type":"fix"},{"label":"feature","type":"feat"}]}
```

- `get_jira_token` and `get_label_mapping` are reads; `set_jira_token` and `set_label_mapping` are
  writes (D1 `may_drive`; a daemon not seen is `not_permitted` and nothing changes).
- `set_jira_token` writes the token into the owning daemon's `<data_dir>/jira/<project id>.token`
  (mode 0600); `null` removes it. The token is never sent back, logged or put in an error: the
  reply is `saved` only. A blank token is `refused` `invalid_token`.
- `set_label_mapping` replaces the mapping (order kept; labels are stored trimmed; several labels may
  share a type). A blank
  label, or one repeating an earlier label ignoring case, is `refused` `invalid_mapping`. `type` is
  a conventional-commit type: `feat`, `fix`, `chore`, `docs`, `refactor`, `test`, `build`, `ci`,
  `perf`, `style`. The reply is the mapping read back from the daemon's settings file.
- A failed write is `refused` `io_failed`. An unknown project is `not_found`; an unknown daemon is
  `not_found` for the gets and `refused` `not_permitted` for the sets (writes are authorized first).
