# Contract: client API

Additions to `crates/micold-core/src/platform/client_api/messages.rs`; the schema and
`packages/protocol/src/generated/client-api.ts` are generated from it. The daemon link is unchanged.

## Request `set_default_model`

```json
{ "id": 7, "type": "set_default_model", "role": "worker", "model": "haiku" }
```

- `role`: `coordinator` or `worker`. `model`: `"default"`, `sonnet`, `opus` or `haiku`. Both required.
- Access: write (owner, operator). Names no daemon. No MCP tool and no link message has it.
- Stored when answered. No running session is changed.

Answer, with the pair as stored:

```json
{ "id": 7, "type": "default_models", "default_models": { "coordinator": null, "worker": "haiku" } }
```

| Refused | When |
|---|---|
| `forbidden` | the caller is a viewer |
| `refused`, reason `invalid_choice` | `model` is any other name or malformed |
| the bad-request error of any request | a missing field, an unknown role, a wrong JSON type |
| `internal` | the store did not take it |

Nothing is stored or audited on a refusal. Setting the value it already has succeeds and is not audited.

## Snapshot and feed

`Snapshot.default_models`, optional: `{ "coordinator": string | null, "worker": string | null }`; `null`
is "Default". Absent: not read yet, or an older orchestrator.

```json
{ "seq": 42, "kind": "default_models", "default_models": { "coordinator": "opus", "worker": "haiku" } }
```

One change carries both values and replaces the pair. It is sent to every client of the tenant, a
viewer's too.

## Client package

- `Snapshot.defaultModels?: DefaultModels` and the change kind `default-models`.
- `orchestrator.setDefaultModel(role, model: string | null): Promise<DefaultModels>`; `null` is sent as
  `"default"`.
- The mock keeps the pair, refuses as above and pushes the change. Starting a coordinator in the mock
  gives it a session on the resolved model, so that the browser spec can observe it.
