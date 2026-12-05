# Contract: daemon settings over `/api/ws` (#2061 M5c)

Additions to `specs/1732-client-ws-api/contracts/ws-protocol.md`. JSON, snake_case, `type`-tagged.
Each example round-trips in `client_api::messages` tests.

## Requests

```json
{"id":1,"type":"get_settings","daemon":"d1"}
{"id":2,"type":"update_settings","daemon":"d1","pull_requests":true}
{"id":3,"type":"update_settings","daemon":"d1","github_issues":false,"jira":true,"worktree_guard":true,"notifications":false,"save_terminal_history":true}
{"id":5,"type":"update_settings","daemon":"d1","default_prompt_template":"Fix {issue}: {issue_title}"}
{"id":6,"type":"update_settings","daemon":"d1","default_prompt_template":""}
```

- `get_settings` is a read request: the settings the daemon's `Welcome` carries, by the names below.
- `update_settings` is a write request (D1 `may_drive`). Each field is optional; an absent field is
  left as it is. It is sent as one `SettingsSet` and answered with the settings read from a fresh
  `Welcome` after the daemon's `OperationOk`, so a second client reads the same. The daemon's
  failure to save is `refused` with reason `io_failed`.
- `default_prompt_template` (M6c1): an empty string clears the template; an absent field leaves it
  as it is. The orchestrator parses it with `PromptTemplate::parse` (feature 1161 FR-005) before any
  `SettingsSet`: an unknown `{name}` is `refused` `unknown_placeholder`, a lone `{` or `}` is
  `refused` `unbalanced_brace`, and the stored template does not change. The `message` names the
  placeholder and lists the valid ones (for logs); the client names it from the text it sent.
- Unknown daemon: code `not_found`; offline: `daemon_unreachable`. An `update_settings` with no field reads the settings and sends no `SettingsSet`.
- Authorization is D1's `may_drive`: a daemon the viewer sees may be driven; there is no read-only token, so a write for a daemon not seen is `refused` `not_permitted` and nothing changes.

## Replies

```json
{"id":1,"type":"settings","settings":{"pull_requests":false,"github_issues":true,"jira":false,"worktree_guard":true,"notifications":true,"save_terminal_history":false,"default_provider":"claude_code","default_prompt_template":"","env_include_enabled":true,"env_include_script_path":"/home/u/.bashrc","env_include_timeout_secs":10}}
{"id":7,"type":"error","code":"refused","reason":"unknown_placeholder","message":"Unknown placeholder {issu}; valid: {issue}, {issue_title}, {issue_body}, {branch}, {type}, {name}"}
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
| `default_prompt_template` | `default_prompt_template` (M6c1; written as typed, refused when it does not parse) |

## M6a1: environment include (client API only, no daemon wire change)

```json
{"id":4,"type":"update_settings","daemon":"d1","env_include_enabled":false,"env_include_script_path":"/home/u/.profile","env_include_timeout_secs":30}
```

`settings` replies carry `env_include_enabled`, `env_include_script_path` and
`env_include_timeout_secs` (the daemon's `env_include_*`). They travel in the same one
`SettingsSet`; the daemon clamps the timeout to 1..=60 and the reply shows the value it kept.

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

## M5d2: GitHub token (protocol 93)

```json
{"id":9,"type":"get_github_tokens","daemon":"d1"}
{"id":10,"type":"set_github_tokens","daemon":"d1","enabled":true}
{"id":11,"type":"set_github_token","daemon":"d1","token":"github_pat_x1"}
{"id":12,"type":"set_github_token","daemon":"d1","token":null}
```

```json
{"id":11,"type":"github_tokens","enabled":true,"saved":false}
```

- `get_github_tokens` is a read; `set_github_tokens` and `set_github_token` are writes (D1
  `may_drive`; a daemon not seen is `not_permitted` and nothing changes; an unknown daemon is
  `not_found` for the get). All three are answered `github_tokens` with the state read back.
- The opt-in is per daemon and off by default. `set_github_token` writes `<data_dir>/github/token`
  (mode 0600), `null` removes it; the opt-in is the marker file `<data_dir>/github/enabled`. A token
  is trimmed and must be one word: blank or with whitespace is `refused` `invalid_token`; a failed
  write is `io_failed`.
- The token is never sent back, logged or put in an error: the reply carries `enabled` and `saved`
  only; `SecretText` redacts it in `Debug`.
- While the opt-in is on and a token is stored, the daemon adds it as one more `github.com` entry
  to its `[[github.tokens]]` for the git credential helper, the `gh` shim, the session git
  environment and add by URL (its own clone), read on every call. A token the configuration file
  names for a repository wins.

## M6a3: start script (read side, no daemon wire change)

```json
{"id":1,"type":"get_startup","daemon":"d1"}
```

```json
{"id":1,"type":"startup","startup":{"configured":true,
  "policy":"script /srv/start.sh, shell /bin/sh, timeout 300 s, on_failure Warn, run OncePerContainer, export_env true",
  "restart_needed":false,
  "last":{"outcome":"warned","reason":{"kind":"exit","detail":"3"},"finished_at":1700000000,
          "output":["npm ERR! 404"]}}}
```

- `get_startup` is a read, answered from the daemon's `config` section (`ConfigRequest`). An unknown
  daemon is `not_found`; an offline one `daemon_unreachable`.
- `configured` is false (and `policy`, `last` absent) for a daemon with no configuration file or with
  neither a `[startup]` table nor a report. `policy` is the daemon's own resolved `startup:` line,
  text as the daemon prints it; the env file's line is not sent.
- `last` is how this start's run went: `outcome` is `ok`, `skipped`, `warned` or `failed`; `reason`
  (absent for `ok` and `skipped`) is `{kind, detail?}` with `kind` `exit` (status), `signal` (number),
  `timeout`, `spawn` (error text) or `file_missing` (path); `finished_at` is Unix seconds. `output`
  holds the end of the script's output for `warned` and `failed` only, never for a run that went well.
- `restart_needed` is the daemon's flag that a restart-only key changed since it started.
- Nothing here writes a script: see *M6a3b* below.

## M6a3b: edit the start script (protocol 101)

```json
{"id":2,"type":"get_startup_script","daemon":"d1"}
{"id":3,"type":"set_startup_script","daemon":"d1","script":{"source":{"inline":"npm ci\n"},
  "shell":null,"timeout_secs":120,"on_failure":"warn","run":"every_start","export_env":true}}
{"id":4,"type":"set_startup_script","daemon":"d1","script":{"source":{"file":"/srv/start.sh"},
  "shell":"/bin/bash","timeout_secs":null,"on_failure":"refuse","run":"once_per_container","export_env":false}}
{"id":5,"type":"set_startup_script","daemon":"d1","script":null}
```

```json
{"id":3,"type":"startup_script","editable":true,"script":{"source":{"inline":"npm ci\n"},
  "shell":null,"timeout_secs":120,"on_failure":"warn","run":"every_start","export_env":true}}
{"id":5,"type":"startup_script","editable":true,"script":null}
```

- Both are **write** access (D1 `may_drive`; a daemon not seen is `refused` `not_permitted`): the
  inline text may hold what the script needs. Relayed to the daemon's `StartupScriptGet` and
  `StartupScriptSet`; an offline daemon is `daemon_unreachable`, and a daemon that does not announce
  `startup-edit/1` on its link (protocol 97-100 still links) is `refused` `unsupported`.
- The daemon writes the `[startup]` table of the configuration file it started with, every other
  key and comment kept, and `env_file` kept as the file has it (the web neither reads nor sets it).
  `source.inline` is kept as `web-startup.sh` beside the file, owner-only (the file keeps its mode); `source.file` must be an
  absolute path of an existing file. `script: null` removes the table, refused `env_file_set` while `env_file` is
  set. `timeout_secs: null` is the daemon's default, 300 s. The reply is the table as written.
- Nothing runs on save: `startup` is restart-only, and `get_startup` answers `restart_needed: true`
  right after a write.
- `editable` is false, and a set `refused` `not_editable`, for a daemon started without a
  configuration file and for a container or pod daemon (its provisioning builds its file).
  `invalid_startup`: blank or over 64 KiB inline text, a relative path or shell, a missing script
  file, a timeout outside 1-3600, or another `startup` key the daemon would not load;
  `config_invalid`: the file would not load for a key outside `startup` (a file it names is missing);
  `io_failed`: the write failed. `get_startup_script` answers the table the file names now, not the
  one the daemon last applied. The file keeps its mode and owner; no directory's mode changes.
