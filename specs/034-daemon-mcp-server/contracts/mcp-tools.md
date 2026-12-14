# Contract: the tools

**Feature**: 034-daemon-mcp-server | Spec: *Operations*, FR-008–FR-018

All tools are scoped to the calling project (FR-010). `session` is a session UUID from
`list_sessions`; `worktree` is a directory name from `list_worktrees`, or `default`.

## Results

- **Success**: `{"content":[{"type":"text","text":<JSON of the output, pretty>}],
  "structuredContent":<output object>, "isError":false}`.
- **Failure** (FR-013): `{"content":[{"type":"text","text":"<category>: <message>"}],
  "structuredContent":{"error":{"category":<category>,"message":<message>}}, "isError":true}`,
  where `category ∈ not_found | invalid_input | conflict | refused_by_policy | needs_confirmation |
  service_error`. A failure changes nothing (FR-013).
- A failure for want of a confirmation (feature 2349, [contracts/mcp-follow-up.md](../../2349-mcp-late-confirmation/contracts/mcp-follow-up.md))
  also carries `"confirmation":{"outcome":<outcome>,"id":<request id>}` inside `error`, and nothing
  else does. `outcome ∈ pending | declined | expired | no_window | target_gone`; `id` is absent
  only for `no_window`, where no prompt was opened.
- Unknown tool name or arguments that do not match the schema: failure with `invalid_input`.

## Rows

`WorktreeRow` = `{ref, display_name, branch|null, path, status: clean|missing|locked|prunable,
app_created: bool, assistant_owned: bool, session_count}`.
`SessionRow` = `{ref, label, ai_cli: "claude_code"|"copilot"|"pi"|"regular_terminal", lifecycle:
idle|starting|running|restarting|failed|interrupted_resumable, activity: unknown|working|
awaiting_input|ended, worktree: <ref>, is_caller: bool}`.

## Tools

| Tool | Input | Output | Policy (evaluated before anything changes) |
|---|---|---|---|
| `whoami` | — | `{session, project:{name,path}, worktree, ai_cli}` | — |
| `list_worktrees` | `{include_hidden?: bool=false}` | `{worktrees:[WorktreeRow]}` — `default` first, then the sidebar's set; hidden (feature 014/029 assistant-owned) rows only with `include_hidden` | — |
| `list_branches` | — | `{branches:[{name, kind: local|remote, checked_out_in: <ref>|null, unavailable_reason: string|null}]}` — the reason is the dialog pre-flight's `BranchSituation` wording (`null` when a new worktree can use it) | — |
| `list_sessions` | `{worktree?: ref}` | `{sessions:[SessionRow]}` | unknown `worktree` → not_found |
| `get_session` | `{session}` | `SessionRow + {failure_reason?}` | — |
| `read_session_output` | `{session, lines?: int=200}` | `{lines:[string], truncated: bool}` | self → invalid_input (FR-015); `lines<1` → invalid_input; `>2000` clamped (FR-012); FR-016 Off → refused_by_policy; not running → conflict naming `start_session` |
| `create_worktree` | `{branch, name?, mode?: new_branch|existing_local|track_remote = new_branch, remote?}` | `WorktreeRow` | Default caller → proceeds as any caller (FR-015a, constitution 1.7.0); invalid name → invalid_input with the dialog's message; pre-flight mismatch → conflict naming the situation |
| `rename_worktree` | `{worktree, display_name}` | `WorktreeRow` | Default caller → refused_by_policy (FR-015a); `default` → invalid_input |
| `delete_worktree` | `{worktree, stop_sessions?: bool=false, delete_branch?: bool=true}` | `{removed: ref, branch_deleted: bool, leftovers:[path]}` | Default caller → refused_by_policy; caller's own worktree → allowed after **confirm**, result `scheduled`, removal deferred (#1602 FR-017); `default` → invalid_input; live sessions and `!stop_sessions` → conflict naming them; then **confirm** (FR-014); the prompt lists the worktree's uncommitted files and unpushed commits, at most 50 each plus a count (#1602 FR-006) |
| `create_session` | `{worktree, ai_cli?: claude_code|copilot|pi, prompt?: string}` | `{session, lifecycle, prompt_delivered: bool|null, prompt_reason?: string}` | CLI availability checked **before** the record is created: not installed → service_error naming it, no record (US2 s5); `null` when no prompt was given |
| `start_session` | `{session}` | `{lifecycle}` | already Starting/Running/Restarting → success, unchanged (FR-012a) |
| `stop_session` | `{session?}` | `{lifecycle}` | omitted or own id → allowed after **confirm**, result `{scheduled: true}`, stop deferred (#1602 FR-011); Idle → success, unchanged; other session → **confirm**; effect: processes end, record `idle`, catalog broadcast |
| `interrupt_session` | `{session}` | `{}` | self → invalid_input (FR-015); not running → conflict (FR-012a); other session → **confirm** |
| `send_session_input` | `{session, text}` | `{}` | self → invalid_input; empty, or line breaks only → invalid_input (FR-012a); a control character other than a line break or a tab → invalid_input; FR-016: Auto → proceed, Confirm each send → **confirm**, Off → refused_by_policy; not running → conflict naming `start_session`; the CLI would ask to trust the folder → conflict (below) |
| `delete_session` | `{session?}` | `{}` | omitted or own id → allowed after **confirm**, result `{scheduled: true}`, delete deferred (#1602 FR-011); otherwise **confirm** |

Order of checks: the arguments alone (invalid_input) → scope (not_found) → input validation that needs
the target (invalid_input) → policy (refused_by_policy) → state conflicts (conflict) and no-ops →
confirmation → effect. So a refused, conflicting or no-op request never shows a prompt (FR-014).
The arguments alone decide: a missing or mistyped argument, a `session` that is not an id, `text`
that is empty, only line breaks or holds a control character, a `display_name` that is empty or
only whitespace. This is checked before any target is looked up, so its answer is the same whether or
not the target exists in this or another project (FR-010).

**confirm** = the FR-014 flow ([protocol-delta.md](./protocol-delta.md) §2): allowed → proceed;
declined → `refused_by_policy` "declined by the user (request <id>)", outcome `declined`; 60 s
unanswered → `needs_confirmation`, outcome `pending`, the prompt kept for 10 minutes; no window →
`needs_confirmation`, outcome `no_window`, no id; unanswered for the 10 minutes, or the answer
already used → `needs_confirmation`, outcome `expired`; target or caller gone → `not_found`,
outcome `target_gone`. Each outcome has its own message text (feature 2349, FR-010).

The six tools that can ask (`delete_worktree`, `stop_session`, `delete_session`,
`interrupt_session`, `send_session_input`, `send_parent_input`) take an optional integer
`confirmation_id`: the id a `pending` reply gave. Repeating the same call with it asks no new
prompt but returns the user's answer. The id is checked after the arguments alone and before scope
(an id this run did not issue, issued to another session, or for another tool or arguments is
`invalid_input`; an ended one fails with its outcome); an allow is then used once, only while the
target is what the prompt named (otherwise `conflict`, nothing done). A retained prompt is
withdrawn when its target or calling session goes away, as a waiting one is (FR-014). If the
connection closes while the first call waits the request is abandoned; after a `pending` reply
the prompt stays.

`create_session` with `prompt`: returns once the prompt is written when the session first reports
ready for input (research R12; "output settled" = the primary terminal produced output and then
none for 1.5 s), or with `prompt_delivered: false` 60 s after the request or on a
failed start (FR-017). When the CLI's own trust record shows it would first ask whether to trust
the session's folder, nothing is typed and the call returns as soon as the session has started, with `prompt_delivered: false`
(R12). `prompt_reason` is present exactly when `prompt_delivered` is `false`, and says which of the
three happened.

`send_session_input` types one submission as that first prompt is typed (R12). Its text is text
only: a control character other than a line break or a tab is a keystroke (Ctrl-C would interrupt
the target without the confirmation `interrupt_session` needs, FR-014), so it is `invalid_input`.
The same trust check applies before any confirmation: when the target CLI's own trust record shows
it would ask whether to trust the session's folder, nothing is typed and the call is a `conflict`
that says to trust the project in that CLI first.

If the agent's HTTP connection closes while a request waits for confirmation, the request is
abandoned: the prompt is withdrawn and nothing changes.

## Logging (FR-018)

Each mutating call writes one `info` line: `caller=<uuid> op=<tool> target=<ref> outcome=<ok|category>`.
`prompt` and `text` never appear in any log line, at any level.
