# Plan (#3160)

## State area

- `micold-core/src/coordination/area_files.rs`: the ask and answer types, the path rules, the version
  (SHA-256 of the bytes). Pure.
- `micold-daemon/src/coordination/state_area/files.rs`: list, read, write (under `COMMITTING`).
- Link: `ClientMsg::CoordinatorAreaFiles { req, coordinator, ask }`, orchestrator-only, capability
  `coordinator-area-files/1`; answered `OperationResult::CoordinatorAreaFiles`. A conflict is an answer, not
  an error, so it carries the current text. Protocol 139 → 140.
- Orchestrator: routes to the daemon of the coordinator's runtime row; stores the event after a write.
- Client API: `ListStateFiles`, `ReadStateFile` (read access), `WriteStateFile` (owner, operator).

## Rules

- Table `implementation_rules` (tenant, project, text, updated_by, updated_at), migration 0048.
- Client API: `GetImplementationRules` (read), `SetImplementationRules` (owner, operator).
- Delivery as the fix rule (#3072): `WorkOrder.rules` / `WorkspaceAccess.rules`, held by the daemon per task,
  rendered by `role_prompt`. Orders are handed out again on a change.
- Briefing paragraph and `rules_changed` event.

## Client

- Desk view `state` (file list, then viewer and editor); phone shows one pane at a time.
- Project settings section "Implementation rules".

See [contracts/api.md](contracts/api.md).
