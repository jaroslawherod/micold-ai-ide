# Contract: daemon link messages for the state area (core `protocol/messages.rs`, milestone 1)

All three variants and their answers land in **one** edit with one `PROTOCOL_VERSION` bump (the current value + 1;
116 on origin/main `6d4da4ea1`), the `version.rs` comment naming #2453/#2460, and the regenerated `SCHEMA_HASH`. The
daemon announces capability `coordinator-area/1` (`CAP_COORDINATOR_AREA` in `work_order.rs` beside the others); the
orchestrator sends none of these to a daemon that did not announce it.

## `ClientMsg::CoordinatorSessionStart`

`{req, coordinator: String, name: String, provider: AiCli, first_prompt: String, require_existing_area: bool}`

1. `require_existing_area` and no area: `OperationError {kind: NotFound, message: "area_missing"}`; nothing created.
2. No area: create the repository, the layout (data-model.md) and the `state` worktree; register the tagged catalog
   project (`area: Some({coordinator, name})`).
3. A live session at `Worktree("state")`: `OperationError {kind: Occupied}` naming it (M2).
4. Create one structured session there, role `coordinator`, depth 0, permission mode as the daemon's own creates
   pick it, `first_prompt` as its first prompt.

Answer: `OperationResult::CoordinatorSessionStarted {session: SessionId, area_created: bool}`.

## `ClientMsg::CoordinatorLedgerWrite`

`{req, coordinator: String, content: String}`: replace `ledger.md` in the area and commit it. `NotFound` when the
area is absent. Answer: `OperationResult::Ok`.

## `ClientMsg::CoordinatorAreaRemove`

`{req, coordinator: String}`: kill and delete the sessions at the area, unregister the tagged project, remove the
worktree and the repository directory. Absent area: success (idempotent). Answer: `OperationResult::Ok`.

## Changed in the same bump

The catalog's project entry gains `area: Option<CoordinatorAreaTag {coordinator, name}>` (`#[serde(default)]`), so a
tagged project appears in `CatalogSnapshot` with its tag and the client labels it by the coordinator's name. It is
not in `LinkAnnouncement::project_identities`.

## Unchanged

`SessionCreate`, `ProjectAdd*`, `SessionSummary`.
