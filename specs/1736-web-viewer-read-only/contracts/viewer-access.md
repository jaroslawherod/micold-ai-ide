# Contract: viewer access on `/api/ws` (#1736)

Revises decision D1 of `crates/micold-daemon/src/orchestrator/authz.rs` (every visible daemon may
be driven by every signed-in user) for viewers.

## Requests

For a connection whose user's role is `viewer` **at the time of the request** (FR-008):

- **Served** (FR-007): every kind `classify` marks `Read`, and the `Follow` kinds:
  `open_transcript`, `close_transcript`, `close_terminal`, `close_setup`, `report_view` (subject to
  the existing daemon-visibility check).
- **Refused** (FR-006): every other kind marked `Write`, among them `send_prompt`,
  `answer_permission`, `set_effort`, `set_permission_mode`, `create_session`, `end_session`,
  `rename_session`, `open_terminal`, `terminal_input`, `terminal_resize`, `open_setup`,
  `run_setup`, `stop_setup`, `get_startup_script`, `set_startup_script`, `set_project_setup`,
  `create_worktree`, `add_project`, `forget_project`, `forget_daemon`, `reconnect_daemon`,
  `dismiss_env_notice`, `restart_task`, `edit_review`, `set_reviewed`, `send_review`,
  `update_settings`, `set_jira_token`, `set_github_tokens`, `set_github_token`,
  `set_label_mapping`. The authoritative list is `classify` itself.

Refusal reply, sent before anything runs and before the daemon list is read:

```json
{"id": 7, "type": "error", "code": "forbidden", "message": "a viewer may not change sessions"}
```

Owner and operator: unchanged; `Write` kinds still pass `refuse_drive` (`refused`,
`not_permitted` for an invisible daemon). `SettingsWrite` kinds: unchanged (owner only).

## Unsolicited messages

```json
{"type": "auth_ok", "user": {"id": "u1", "name": "Ada", "role": "viewer"}}
{"type": "role_changed", "role": "operator"}
```

- `auth_ok`: first message after sign-in (wire shape unchanged; now part of `ServerMessage`).
- `role_changed`: sent at most once per change, within 5 s of the change being stored (SC-004),
  with no client frame needed: on the user's `AuthEvent::Changed`, on the 1 s revalidation tick, or
  before the reply to the next request. A client that does not know it ignores it.

## Client API (`packages/protocol/src/api.ts`)

```ts
export type CallerRole = UserRole | "unknown";
interface OrchestratorApi {
  caller: { get(): CallerRole; subscribe(cb: (r: CallerRole) => void): Unsubscribe };
}
export function mayChange(role: CallerRole): boolean; // owner | operator
```
