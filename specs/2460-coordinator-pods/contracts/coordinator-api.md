# Contract: coordinator runtime requests on `/api/ws` (core `client_api/messages.rs`)

All are user-only (`classify` = `Access::Write`: owner and operator pass, a viewer gets `forbidden` before the
handler). No MCP tool and no link message kind carries them, so a coordinator or worker session cannot call them
(the M12a pattern: `unknown_tool` for an unlisted name). Each accepted request appends one audit entry through the
existing `audit(...)` helper (`coordinator.removed`, `coordinator.started`, `coordinator.session_started`), as M12a
audits its own. Generated schema and TypeScript are regenerated with `scripts/api-types.sh`.

## `start_coordinator_session` (milestone 1)

Request: `{id, type: "start_coordinator_session", coordinator: string, daemon: string}`. Starts the coordinator's
session in its state area on `daemon` (a daemon the user can reach), for a coordinator with no dedicated pod
(US1.4, US5). Answer: `{type: "coordinator_runtime", id, runtime: CoordinatorRuntimeView}`.

## `start_coordinator` (milestone 2)

Request: `{id, type: "start_coordinator", coordinator: string}`. Accepted only for a `failed` coordinator with a
dedicated pod; begins a new series (FR-005). Answer: `coordinator_runtime`.

## `remove_coordinator` (milestone 1 for the state area, milestone 3 for the pod)

Request: `{id, type: "remove_coordinator", coordinator: string}`. Stops the session, releases the pod (milestone 3),
removes the state areas (FR-020) and, from milestone 4, the area backup (FR-023). Answer: `coordinator_runtime` with state `removing` or `removed`.

## `get_coordinator_runtime`

Request: `{id, type: "get_coordinator_runtime", coordinator: string}` (`Access::Read`). Answer:
`coordinator_runtime`.

## `CoordinatorRuntimeView`

`{coordinator, name, placement: "dedicated" | "none", state, cause?: string (i18n key), cause_detail?: string,
attempts: number, session?: string, briefing?: string}`. It has no daemon or instance field (SC-006). `state` is
`not_started` for a created coordinator with no runtime row yet (a coordinator with no dedicated pod before its first
`start_coordinator_session`), else the row's state (data-model.md).

Milestone 4 adds `backup?: {head: string, size: number, received_at: number, cause?: string (i18n key)}`: the stored
area backup of a dedicated coordinator (FR-023), absent when there is none. It never carries the bundle bytes.

## `ProvisionedSummary` (extended, milestone 2)

Gains `coordinator?: {id, name, state, cause?}` for a row that is a coordinator's dedicated daemon, so the provisioned
daemons list shows the coordinator's state and cause (FR-015).

## Refusals

| case | error |
|---|---|
| viewer | `forbidden` |
| unknown coordinator | `not_found` |
| the implicit coordinator (`implicit`) | `refused`, reason `implicit_coordinator` (FR-018) |
| a removed coordinator | `refused`, reason `removed` |
| `start_coordinator` on a coordinator not `failed` | `refused`, reason `not_failed`, message names its state |
| `start_coordinator` on one with no dedicated pod | `refused`, reason `no_dedicated_pod` |
| `start_coordinator` where the orchestrator makes no dedicated pods now (no template, no cluster client at boot) | `refused`, reason `pods_unavailable`; the coordinator stays `failed` |
| `start_coordinator_session` on one with a dedicated pod | `refused`, reason `dedicated_pod` |
| `start_coordinator_session`: daemon unknown or offline | `not_found` / `refused`, reason `daemon_offline` |
| `start_coordinator_session`: daemon lacks `coordinator-area/1` | `refused`, reason `daemon_too_old` |
| a live coordinator session already in the area | `refused`, reason `occupied` (M2 binding) |
| `start_coordinator_session` on one being removed (`removing`) | `refused`, reason `removed` (R10) |
| `start_coordinator_session` on one `running` on another daemon | `refused`, reason `running_elsewhere` (FR-013: one live session) |
| provisioned-daemon `stop`, `remove`, `replace`, `edit` or `start` of a coordinator's daemon | `refused`, reason `coordinator_owned`, message names the coordinator and says the daemon is the owner's once the coordinator is removed; a removing or removed coordinator owns no daemon (FR-015) |
| store failure | `internal` |
