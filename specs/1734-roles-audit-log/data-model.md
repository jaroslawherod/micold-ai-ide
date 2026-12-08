# Data model

No table changes. `audit_log` (seq, tenant_id, at, actor, action, target, detail) is as in migration 0001.

| Entity | Notes |
|---|---|
| Role | `micold_core::orchestrator::Role` (owner, operator, viewer; viewer default). Unchanged. |
| Access | `classify::Access` (`Read`, `Write`, `SettingsWrite`). Unchanged; three kinds move to `Read`. |
| Outcome | New, `authz`: `Allow` or `Refuse { reason }`; a pure function of (Role, Access). |
| AuditPolicy | New, `classify`: `Gate`, `SelfAudited`, `Silent`; exhaustive over request kinds; table below. |
| Audit entry | `AuditEntry`: actor = user id (or `session:<id>` for MCP later), action = request kind, target = session id, else daemon id, else empty, detail = `allowed` or the refusal reason. Never body text. |
| AuditRow (wire) | `{seq, at, actor, action, target, detail}` of `AuditEntry`. |
| AuditPage (wire) | `{entries: [AuditRow], next: seq or null}`. |

Validation: `limit` clamped to 1..=200; `before` a `seq`; `actor` an exact match. Empty log gives an empty `entries` and `next: null`.

## Audit policy by kind (the literal for the exhaustiveness test)

| Kinds | Class | Policy | Target |
|---|---|---|---|
| ping, list_*, read_session, subscribe, get_* (except `get_startup_script`), review_status, file_diff, pr_file_diff, render_prompt_template, open_transcript, close_transcript, report_view | Read | Silent | none |
| list_enrollment_tokens, list_audit_log | SettingsWrite (owner-only read) | Silent (refusal audited) | none |
| terminal_input, terminal_resize | Write | Silent (refusal not audited) | n/a |
| open_terminal, close_terminal | Write | Gate | session id |
| end_session, rename_session, send_prompt, answer_permission, set_effort, set_permission_mode | Write | Gate | session id |
| create_session (daemon id), add_project, forget_project, forget_daemon, reconnect_daemon, dismiss_env_notice, create_worktree, restart_task, edit_review, set_reviewed, send_review, run_setup, stop_setup, open_setup, close_setup, set_project_setup, get_startup_script, set_startup_script | Write | Gate | daemon id (project or task id where the request names one) |
| update_settings, set_jira_token, set_github_tokens, set_github_token, set_label_mapping | Write | Gate | daemon id |
| add/replace/remove_github_token, map_project_token, the four upstream kinds, update_project | SettingsWrite | Gate (inner appends removed) | token, upstream or project name |
| set_daemon_env_allowlist | SettingsWrite | Gate | daemon id |
| invite_create, user_set_role, user_remove, identity_unlink, create_enrollment_token, revoke_enrollment_token, revoke_daemon | SettingsWrite | SelfAudited | n/a |

`target()` precedence: session id; else token, upstream or project name; else project/task id; else daemon id; else empty. `create_session` has no session id before it runs, so it targets its daemon id. Where a table row says another target, this rule decides. An explicit row wins over a wildcard (`list_*`, `get_*`); `list_audit_log` is added to `KINDS` by this feature.

A request with no target field writes the empty string. The test walks `KINDS` and fails for a kind
absent from this table.
