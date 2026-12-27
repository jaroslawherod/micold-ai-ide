# Contract: a coordinator's MCP tools

Only the behaviour on the coordinator's path (routed to the orchestrator) changes. No tool can read
or change a coordinator's choices (FR-007).

## `create_worktree` (called by a coordinator)

`model` and `effort` (already in the schema) are now honoured: per value, a named one starts the
worker on it (an explicit `"default"` starts it on the CLI's own, not on the worker default); an
absent one starts it on the coordinator's worker default; with neither, as today. The default is
read once, when the call is handled. A value outside the schema's lists is refused as today
(`invalid_argument`). `structured` is now honoured too: `structured: false` starts a terminal
session, and a non-structured start ignores `model`, `effort` and the worker default.

## `start_task`

No new arguments. The worker starts on the coordinator's worker default read when the call is
handled.

## `create_session` (called by a coordinator, on an existing unit)

As today it switches the running worker's model when `model` is named; it now also sets the effort
when `effort` is named (dropped today). An absent value leaves the worker's current value.

## Tool descriptions

`create_worktree`'s and `start_task`'s descriptions add one sentence: a coordinator's workers start
on its worker default model and effort unless the call names its own.
