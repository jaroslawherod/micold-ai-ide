# Contract: coordinator requests on `/api/ws` (core `client_api/messages.rs`)

Both are user-only requests (`classify` = `Access::Write`: owner and operator pass, a viewer gets `forbidden` before the handler). No daemon MCP tool and no link message kind carries them.

## `create_coordinator`

Request: `{id, type: "create_coordinator", name: string, projects: string[], template?: string}`. `template` is accepted and ignored (M16).

Answer: `{type: "coordinator", id: <request id>, coordinator: {id, name, projects}}` (`ServerBody::Coordinator`; projects sorted, duplicates once).

## `set_coordinator_projects`

Request: `{id, type: "set_coordinator_projects", coordinator: string, projects: string[]}`. Replaces the selection; the same set succeeds and is not audited.

Answer: the same `coordinator` body.

## Refusals

| case | error |
|---|---|
| viewer | `forbidden` |
| unknown coordinator | `not_found` |
| a project not in the tenant registry | `refused`, reason `unknown_project` |
| name used in the tenant | `refused`, reason `duplicate_name` |
| name `implicit` | `refused`, reason `reserved_name` |
| a set of the `implicit` coordinator (FR-008: it keeps an empty selection) | `refused`, reason `reserved_name` |
| blank name or over 128 bytes | `refused`, reason `invalid_name` |
| more than 256 projects | `refused`, reason `too_many_projects` |
| an empty project id | `refused`, reason `invalid_project` |
| store failure | `internal` |

A refusal stores nothing and appends no audit entry. `daemon()` of both requests is `None`. The generated schema and TypeScript are regenerated with `scripts/api-types.sh`.
