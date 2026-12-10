# Research: Composer model, effort and permission controls (#2344)

Each decision names what was chosen, why, and what was rejected. Paths are relative to the
repository root.

## R1. How the web client sets a session's model (FR-004, FR-009)

- **Decision**: add a client API request `set_model { daemon, session, model? }` beside
  `set_effort` in `crates/micold-core/src/client_api/messages.rs` (`RequestBody::SetModel`). The
  orchestrator's `ws.rs` dispatches it to a new `Directory::set_model` (default `unsupported()`, as
  `set_effort`), whose daemon-backed impl in `orchestrator/directory.rs` parses the name with
  `ModelName::parse` and sends the daemon's existing `ClientMsg::SetSessionModel { req, session,
  model: ModelChoice }` through `operate(daemon, session, false, CREATE_DEADLINE, ..)`, the same
  path `effort()` uses. Absent `model` is `ModelChoice::Default`.
- **Rationale**: the daemon already persists the choice, defers it past a running turn, asks an
  idle CLI first and reports a refusal (`crates/micold-daemon/src/state.rs` `pick_model`,
  `server.rs` `ClientMsg::SetSessionModel`). Copying the `set_effort` path keeps one shape for the
  three session choices and needs no daemon change (FR-009).
- **Alternatives rejected**: (a) a generic `set_session_choice { kind, value }`: changes the
  meaning of nothing today but merges three requests whose validation differs, and FR-009 allows
  only an added set-model request. (b) Sending the model with the next prompt: the daemon has no
  such field, so it would be a daemon change (out of scope).

## R2. Wire form of the model on the request and the session row (FR-003, FR-006)

- **Decision**: a plain string, absent for the CLI default: `model?: string` on `set_model`, and
  `Session.model: Option<String>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`)
  on the session row, mapped in `directory.rs` `add_project` from `SessionSummary.model`
  (`ModelChoice::Default` to `None`, `Named(n)` to `Some(n.as_str())`), exactly as `effort` is.
- **Rationale**: matches `effort` on both the request and the row; older rows without the field
  read as Default (spec edge case). `ModelChoice` has no `JsonSchema` derive and its serde form
  (`{"Named": ..}`) is a daemon-store form, not a client one.
- **Alternatives rejected**: exposing `ModelChoice` itself (externally tagged enum, awkward in the
  generated TypeScript, and couples the client to the store format); a `"default"` sentinel
  string (a model could in principle be named that; the CLI's own `set_model` uses it, the row
  should not).

## R3. Validation and refusal of a model name (FR-005)

- **Decision**: the orchestrator refuses a name `ModelName::parse` rejects with reason
  `invalid_model` before asking the daemon (as `invalid_effort`). A daemon `OperationError`
  (the CLI refused, or no answer) is passed on as `refused` with the daemon's kind
  (`refusal_reason`), as for effort and mode. The client shows "The model was not changed." and the
  translated reason through `errorKeyOf`, the same `ChipFailure` the effort and mode chips use;
  `invalid_model` gets a catalog key in `apps/client/src/features/session/errors.ts`.
- **Rationale**: FR-005 asks for the refusal to show "the way a refused effort or mode change
  does". The client `ApiError` (`packages/protocol/src/api.ts`) carries a reason, not the
  daemon's message text, for every request; effort and mode show the translated reason only.
- **Alternatives rejected**: relaying the CLI's message text into the chip: needs `ApiError` to
  carry the message for every request and an untranslated string in the UI (Principle V); a
  change to every refusal path, larger than this feature. Recorded as a follow-up candidate.
- **Deferred refusal** (busy session): the daemon answers `ok` at once and, when the CLI refuses
  at the turn's end, restores the previous choice (`state.rs` `DeferredPick`). The row upsert
  reverts the chip; this matches effort today (`DeferredEffort`). No extra wire is added.

## R4. How a change reaches every window (FR-006, US3)

- **Decision**: no new push. `Session` rows are diffed whole in
  `crates/micold-core/src/client_api/diff.rs` (`Row::small` compares every field but `state`), so
  a changed `model` is an `upsert` of the row on the existing feed. The chip reads
  `session.model` passed down `SessionContent` -> `TranscriptView` -> `Composer` like `effort`.
- **Rationale**: the effort chip already converges across windows this way
  (`crates/micold-daemon/tests/orchestrator/ws_structured.rs`
  `a_sessions_effort_is_set_and_carried_on_its_row`).
- **Alternatives rejected**: a dedicated `model_changed` push: duplicates the row.

## R5. Which models the chip offers (FR-003)

- **Decision**: `default`, then `MODEL_SHORTCUTS` (`sonnet`, `opus`, `haiku`) mirrored in the
  client as a `MODEL_SHORTCUTS` constant with a comment naming
  `micold_core::structured::model::MODEL_SHORTCUTS` (the effort chip mirrors `EFFORT_LEVELS` the
  same way), plus the row's current name when it is none of those. Labels from the catalog
  (`model.default`, `model.sonnet`, `model.opus`, `model.haiku`); an unknown name is shown as is.
- **Rationale**: the client API does not relay the CLI's reported model list (spec Out of Scope).
- **Alternatives rejected**: sending the shortcut list over the API: a further API addition FR-009
  does not allow; generating it into `@micold/protocol`: the generator emits types from the
  schema, not constants.

## R6. Placement and component structure (FR-001, FR-002, FR-007, FR-008)

- **Decision**: the existing always-mounted `composer-actions` row under the bar
  (`Composer.tsx`) always shows three chips in the order Model, Effort, Mode; the `settings`
  state and the `composer-menu-mode` / `composer-menu-effort` menu items go. The chips move to a
  new feature module `apps/client/src/features/transcript/SessionChoiceChips.tsx` (`ModelChip`,
  `EffortChip`, `ModeChip`, with `useChipRequest` and `ChipFailure` moved, not copied), each built
  on the shared `ChoiceChip`. The row keeps `flexWrap: "wrap"`, so chips wrap at 360 px.
- **Rationale**: FR-002 as decided by the user (ledger D3). The effort and mode chips keep their
  code unchanged (FR-007), only their mount changes. Moving them out keeps `Composer.tsx` under
  its current size as a third chip is added.
- **Alternatives rejected**: a new shared `SessionChoiceRow` component in `components/`: the chips
  call `useApi` and are session-specific, so they are a feature view; the reusable part
  (`ChoiceChip`) is already shared (Principle VIII). Keeping the chips in `Composer.tsx`: grows a
  420-line file by a third chip.

## R7. Access in network mode

- **Decision**: `set_model` is classified like `set_effort` and `set_permission_mode` in
  `crates/micold-core/src/client_api/classify.rs` (a write request, `KINDS` list, sample in its
  test). The user guide's network-mode list adds "set the model".
- **Alternatives rejected**: a settings-level permission: the model is a per-session choice like
  effort, which every signed-in user may set.

## R8. Generated types and checks

- **Decision**: regenerate with `mise run api-types` (schema, `packages/protocol/src/generated/client-api.ts`,
  FR-012 vectors); CI's `scripts/api-types.sh --check --ts-only` and micold-core's
  `client_api_schema` test catch drift. `OrchestratorApi.setModel(ref, model | null)` is added to
  `packages/protocol/src/api.ts`, `RealOrchestratorApi` and the mock (`mock/index.ts`, beside
  `setEffort`).
- **Rationale**: Principle V, generated types only.

## R9. End-to-end proof (Principle I)

- **Decision**: the real-stack spec `apps/client/e2e/stack/structured.spec.ts` gets a model test
  next to "FR-030: the effort is switched", through web client, orchestrator and daemon. The
  stand-in CLI (`apps/client/e2e/stack/fake-cli/claude`) answers every `control_request`
  `success`, so `set_model` is accepted; the chip label follows the row the feed upserts, which
  proves the daemon kept the choice, and a page reload checks persistence (SC-003).
- **Rationale**: the stand-in stands for the CLI only; the orchestrator and daemon under test are
  real, as for the effort test. The CLI's own refusal is covered by the daemon's existing
  `crates/micold-daemon/tests/structured_model.rs`.
