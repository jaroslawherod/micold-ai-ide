# Contract: client API additions (#2344 FR-009)

Extends [specs/2061-web-desktop-parity/contracts/structured-ws.md](../../2061-web-desktop-parity/contracts/structured-ws.md).
Two additions only; no existing request or field changes meaning, and the daemon wire is
unchanged (`ClientMsg::SetSessionModel` exists since protocol 66).

## Request `set_model`

```json
{"id":7,"type":"set_model","daemon":"d1","session":"s9","model":"opus"}
{"id":8,"type":"set_model","daemon":"d1","session":"s9"}
```

- `model` names a model (a shortcut such as `sonnet`, `opus`, `haiku`, or any name the CLI
  accepts) or is omitted (or `null`) for the CLI's default.
- A name that is blank, has whitespace, starts with `-` or is over 128 bytes is answered
  `{"type":"error","code":"refused","reason":"invalid_model"}` without asking the daemon.
- Otherwise the orchestrator sends `SetSessionModel { session, model }` to the session's daemon and
  passes on its answer: `OperationOk` is `ok`; `OperationError` is `refused` with the daemon's kind
  in snake_case (`refused` when the CLI refused the model or did not answer). An unknown session is
  refused as for `set_effort`; an offline daemon as for every daemon request.
- A busy session's choice is answered `ok` at once and applies from the next turn; if the CLI later
  refuses it, the daemon restores the previous choice and the row reverts.
- Access: a write request, like `set_effort` and `set_permission_mode` (every signed-in user in
  network mode).

## Session row field `model`

```json
{"id":"s9","location_id":"..","name":"..","kind":"structured","model":"opus","effort":"high", "...": ".."}
```

- `model`: the session's model choice; absent for the CLI default (and on rows from before this
  feature). A change made from any client (web, desktop through the daemon) reaches every web
  client as an `upsert` of the row on the existing feed.

## TypeScript

`OrchestratorApi.setModel(ref: TerminalRef, model: string | null): Promise<void>` in
`packages/protocol/src/api.ts`; `null` omits `model`. Implemented by `RealOrchestratorApi` and the
mock (which updates the mock session row's `model` and emits its upsert, as `setEffort` does).
