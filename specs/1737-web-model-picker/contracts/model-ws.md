# Contract: the model on `/api/ws` (#1737)

Additions to `specs/2061-web-desktop-parity/contracts/structured-ws.md`. JSON, snake_case,
`type`-tagged. Each example round-trips in a `client_api::messages` test.

## Requests

```json
{"id":1,"type":"set_model","daemon":"d1","session":"s9","model":"opus"}
{"id":2,"type":"set_model","daemon":"d1","session":"s9"}
{"id":3,"type":"create_session","daemon":"d1","project":"p1","location":"l1","kind":{"provider":"claude_code"},"model":"opus","prompt":"fix the login test"}
```

- `set_model` names a model or omits `model` for Default. It is a write request (`may_drive`).
  Answered `ok` once the daemon accepted the pick: applied (idle), deferred to the turn's end
  (busy), or stored for the next launch (not running).
- A name `ModelName::parse` refuses is `refused` `invalid_model` (its sentence as `message`), with
  nothing sent to the daemon.
- A daemon refusal is `refused` `model_refused`, `message` = the daemon's text: Claude Code's reason
  for an idle session, `TERMINAL_MODEL_REFUSAL` for a terminal session (the choice is kept for its
  next structured launch).
- `create_session.model` (absent = Default) is stored before the first launch. Refused
  `invalid_model` as above, `not_structured` with `kind: "terminal"` or a provider other than
  `claude_code`, and `daemon_outdated` for a daemon announcing protocol < `MODEL_AT_CREATE_PROTOCOL_VERSION` (the next free version when M2 starts) when not Default.

```json
{"id":1,"type":"ok"}
{"id":1,"type":"error","code":"refused","reason":"model_refused","message":"Model 'gpt-9' not found"}
```

## Session row

```json
{"id":"s9","location_id":"l1","name":"claude","kind":"structured","provider":"claude_code","model":"opus","state":"idle","reachable":true}
```

- `model` is absent for Default and for a terminal session; `provider` is the id `list_providers`
  uses. An accepted change, a deferred one Claude Code accepted, and a refused deferred one put
  back all reach every client as a row update.

## Model list and markers

```json
{"id":4,"type":"transcript_opened","session":"s9","entries":[],"models":[{"value":"default","display_name":"Default (recommended)","description":"Opus 4.7"},{"value":"sonnet","display_name":"Sonnet"}]}
{"type":"models_reported","session":"s9","models":[{"value":"haiku"}]}
{"type":"transcript_entries","session":"s9","entries":[{"seq":5,"role":"system","kind":"model_changed","text":"claude-opus-4-7","truncated":false}]}
{"type":"transcript_entries","session":"s9","entries":[{"seq":6,"role":"system","kind":"model_refused","text":"Model 'gpt-9' not found","model":"gpt-9","truncated":false}]}
```

- `models` is the list of the snapshot's last `CommandsReported`; absent when the CLI never
  reported. `models_reported` follows each later report on every socket following the transcript,
  carrying `raw` like `transcript_entries`. Effort support is not sent.
- `model_changed` (text: the model Claude Code resolved) and `model_refused` (text: Claude Code's
  reason; `model`: the name refused) are shown with and without `raw`.

## Implemented (M1, revised)

The list and the resolved id ride on the transcript like the command list (#2351): `transcript_opened`
carries `models` (rows of `value`, `display_name?`, `description?`) and `resolved_model` (the full id
from `system/init` or an accepted `set_model`); the push is `transcript_models` `{session, models,
resolved_model?, raw?}` (not `models_reported`). The client parses the version from `resolved_model`
(`apps/client/src/features/transcript/modelName.ts`); the row type is provider-neutral so an ACP
backend (specs/2740) can fill it later. `model_changed`/`model_refused` entries and `provider` on the
row are not built: #2344 already shows refusals on the chip.
