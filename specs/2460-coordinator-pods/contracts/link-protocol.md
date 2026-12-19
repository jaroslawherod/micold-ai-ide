# Contract: daemon link messages for the state area (core `protocol/messages.rs`, milestone 1)

All three variants and their answers land in **one** edit with one `PROTOCOL_VERSION` bump (the current value + 1;
116 on origin/main `6d4da4ea1`), the `version.rs` comment naming #2453/#2460, and the regenerated `SCHEMA_HASH`. The
daemon announces capability `coordinator-area/1` (`CAP_COORDINATOR_AREA` in `work_order.rs` beside the others); the
orchestrator sends none of these to a daemon that did not announce it.

## Who may send them

Only the orchestrator, on its own conversation over the link. The daemon refuses all three with
`OperationError {kind: Refused}` on any other connection (a local socket, the loopback listener). On the link a
relayed client's conn and the orchestrator's own look alike, so the orchestrator relays none of the three from a
client: it ends that client's conn (`StreamEnded {reason: closed}`) instead (`routing::ORCHESTRATOR_ONLY`).

## `ClientMsg::CoordinatorSessionStart`

`{req, coordinator: String, name: String, provider: AiCli, first_prompt: String, require_existing_area: bool}`

1. `require_existing_area` and no area: `OperationError {kind: NotFound, message: "area_missing"}`; nothing created.
2. No area: create the repository, the layout (data-model.md) and the `state` worktree; register the tagged catalog
   project (`area: Some({coordinator, name})`). A repository whose branch `state` is there but whose worktree is
   lost gets the worktree added again on that branch, history kept (`area_created: false`); what was left at its
   path without a `.git` link is moved aside, not deleted. Only a repository with no `state` branch is removed and
   made again. Creations and removals of areas run one at a time on a daemon.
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
