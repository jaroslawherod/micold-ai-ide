# Data model: Structured Auto permission mode (#2206)

## PermissionMode (core, `session.rs`)

| Variant | Declaration order (postcard index) | CLI name | Label | In `ALL` position |
|---|---|---|---|---|
| Default | 0 | `default` | Default | 2 |
| AcceptEdits | 1 | `acceptEdits` | Accept edits | 3 |
| Plan | 2 | `plan` | Plan | 4 |
| Bypass | 3 | `bypassPermissions` | Bypass | 5 |
| **Auto** (new) | **4** | `auto` | Auto | 1 |

`ALL: [PermissionMode; 5]` = Auto, Default, AcceptEdits, Plan, Bypass (control order). `from_cli`
searches `ALL`; `dontAsk`, `manual` and unknown names return `None`. `is_default` is true only for
Default. Persistence: `StoredSession.permission_mode` by variant name, skipped when Default; `"Auto"`
is new. Valid transitions: any structured mode to any other, by the user; Auto to Default by CLI report
(fallback, sets the flag below); plan approval to AcceptEdits (942, unchanged).

## Session / StoredSession / SessionSummary: `auto_unavailable: bool`

Default false; stored and sent only when true (`skip_serializing_if`); set by the fallback rule
(research R5); cleared by any user mode change and when a session is created. Per session; never read
for a terminal session. Wire: one new field on `SessionSummary` (postcard layout changes: PROTOCOL_VERSION
108). `SessionCreate` and `SetPermissionMode` are unchanged in shape (the enum carries the new index).

## Client API (`client_api/messages.rs`)

| Item | Shape |
|---|---|
| `ClientPermissionMode` | enum, snake_case: `auto`, `default`, `accept_edits`, `plan`, `bypass`; `JsonSchema`; `From` both ways with `PermissionMode` |
| `CreateSession.permission_mode` | `Option<ClientPermissionMode>`; absent = Default in M1; from M2 Auto for a structured claude_code session on a daemon announcing the capability, else Default; present with a terminal or non-structured create = refused (942 FR-018 sentence) |
| `SetPermissionMode` request | `{daemon, session, mode}`; `ok` or `refused{reason}`; routed like `SetEffort` |
| `Session.permission_mode` | `Option<ClientPermissionMode>`: present for a structured session |
| `Session.auto_unavailable` | bool, omitted when false |

## Capability

`work_order::CAP_PERMISSION_AUTO = "permission-auto/1"`: a daemon announcing it reads `Auto`. The
orchestrator sends `Auto` only to such a daemon (research R2); an explicit `auto` to another is refused, an absent mode resolves to Default.

## Mode report (derived, not stored)

`init`/`status` `permissionMode` string → `Option<PermissionMode>` via `from_cli`; `None` logs once per
session (the existing `unknown_mode_logged`).
