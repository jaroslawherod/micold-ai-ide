# Contract: orchestrator ↔ daemon link

`PROTOCOL_VERSION` 122 → 123; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97. New capability
`session-picks/1` (`micold_core::work_order::CAP_SESSION_PICKS`), announced by a daemon that stores
picks at creation.

## `ClientMsg::CoordinatorSessionStart`, `ClientMsg::SessionCreate`, `ClientMsg::WorkspaceProvision`

Each gains two trailing fields, always written (postcard is not self-describing), read as `Default`
when absent in JSON:

| Field | Type |
|---|---|
| `model` | `ModelChoice` (`Default` or `Named(ModelName)`) |
| `effort` | `EffortChoice` (`Default` or `Level(EffortLevel)`) |

- The orchestrator puts a non-default value only on a message for a daemon announcing
  `session-picks/1`, and only for a structured session; otherwise both are `Default`.
- The daemon, after creating the session record and before spawning it, stores a non-default value
  on a structured session (`keep_model`, `keep_effort`). A failure to store is logged and the start
  goes ahead. A terminal session ignores them.
- The answer of each message is unchanged.

## `SessionSummary`

Gains trailing `reported_model: Option<String>` (defaulted): the model the structured session's CLI
last reported (`init` or a model change), `None` before it has or for a terminal session. Re-sent
whenever it changes, as the summary is today.
