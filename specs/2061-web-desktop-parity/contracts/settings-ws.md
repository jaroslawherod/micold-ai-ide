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
