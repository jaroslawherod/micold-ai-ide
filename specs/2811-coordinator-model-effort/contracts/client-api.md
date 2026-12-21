# Contract: client API (orchestrator WebSocket)

Types live in `crates/micold-core/src/client_api/messages.rs` and are generated to
`packages/protocol/src/generated/client-api.ts`.

## `CoordinatorChoicesWire`

```json
{ "model": "opus", "effort": "high", "worker_model": "sonnet", "worker_effort": null }
```

Each field optional; absent or `null` is "Default". A model is one of `sonnet`, `opus`, `haiku`;
an effort one of `low`, `medium`, `high`, `xhigh`, `max`.

## `create_coordinator` (changed)

Adds optional `choices: CoordinatorChoicesWire`. Absent = all "Default" (today's behaviour).
Refusals: today's, plus `invalid_choice` (reason names the field) with nothing created.
Answer `coordinator` (`CoordinatorRow`, now with `choices`). User-only, as today.

## `set_coordinator_choices` (new)

```json
{ "type": "set_coordinator_choices", "coordinator": "<id>", "choices": { … } }
```

Replaces all four values. Answer `coordinator` (`CoordinatorRow`). Refusals: `forbidden` (a
viewer, before the handler), `not_found`, `invalid_choice`. Nothing changes on a refusal. A changed
set appends one audit entry `coordinator.choices_set`; the same set appends none. A running session
is never changed or restarted.

## `CoordinatorRow`, `CoordinatorView` (changed)

Add `choices: CoordinatorChoicesWire` (always present, all `null` for a coordinator with none).
`CoordinatorView` rides the existing `changes` feed, so a change shows on every open page.

## `Session` (changed)

Adds `reported_model?: string`: the model the session's CLI last reported, absent before it has.
`model` and `effort` keep their meaning (the stored choice).

## Strings

New i18n keys under `coordinator.choices.*` (dialog labels "Coordinator", "Workers", header labels,
edit action, `invalid_choice` reason). None names a daemon, pod or node (FR-011).
