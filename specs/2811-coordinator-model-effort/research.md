# Research: Choose the model and effort of a coordinator and of its workers

Each decision: what was chosen, why, and what was rejected.

## R1. Apply the choice at session creation, not by a switch after it

- **Decision**: carry `model` and `effort` on the link messages that create a session
  (`CoordinatorSessionStart`, `SessionCreate`, `WorkspaceProvision`); the daemon stores them on the
  record with `keep_model`/`keep_effort` before `spawn_session_start`, so the first launch carries
  `--model`/`--effort` (`structured::model::launch_args`, `provider.rs` `effort_args`).
- **Rationale**: the spec asks that the session *starts* on the choice. The daemon's own MCP create
  (`ops::create_record`) already stores picks before the first launch for the same reason. The
  coordinator session's first prompt (the briefing) is typed once the CLI is ready, so a switch sent
  after the create would race the briefing's first turn.
- **Rejected**: (a) calling the existing `set_model`/`set_effort` link requests right after the
  create: the CLI has already launched on its defaults, the briefing may already be answered by the
  default model, and the transcript shows a model change the user never made. (b) Storing the
  choice on the orchestrator and having the daemon ask for it at launch: a new round-trip on every
  launch for a value known at creation.

## R2. Gate the new wire fields on a capability `session-picks/1`

- **Decision**: trailing `#[serde(default)]` fields, `PROTOCOL_VERSION` 122 → 123,
  `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97, and the orchestrator puts non-default values on the
  message only for a daemon announcing `session-picks/1` (announced from
  `crates/micold-daemon/src/orchestrator_link/mod.rs`, checked with `directory.announced`).
- **Rationale**: the precedent of `WorkOrder.tracker` (handed only to a daemon announcing
  `issue-tracker/1`) and `SessionSummary.binding_notice`; an older daemon cannot store a pick it does
  not know, and FR-003a says the start goes ahead anyway.
- **Rejected**: raising `MIN_COMPATIBLE_PROTOCOL_VERSION` (refuses every older daemon for a cosmetic
  gain); a new message per pick (three new messages for two fields).

## R3. The offered and accepted lists are the session chips' lists

- **Decision**: models = `structured::model::MODEL_SHORTCUTS` (`sonnet`, `opus`, `haiku`), efforts =
  `structured::effort::EFFORT_LEVELS` (`low` … `max`), plus "Default". The orchestrator validates
  against the same Rust constants; the client imports them from one shared module (moved out of
  `SessionChoiceChips.tsx`, which mirrors the Rust constants today).
- **Rationale**: FR-006 asks for "the same lists a session's own pickers offer today"; the web
  composer's `ModelChip` offers `MODEL_SHORTCUTS` and `EffortChip` offers `EFFORT_LEVELS`. The
  coordinator and its workers run the tenant's default CLI, Claude Code (`AreaAsk::Start` sends
  `AiCli::ClaudeCode`, `start_worktree` uses `provider_id(AiCli::ClaudeCode)`).
- **Rejected**: the CLI-reported model list (`reported_models`): it exists only on a daemon, per
  running session, after the CLI's `initialize`; the dialog runs before any coordinator session
  exists and the orchestrator holds no such list. Accepting any well-formed `ModelName` would break
  SC-006.

## R4. No per-model effort filtering in the pickers

- **Decision**: every effort level is offered next to every model.
- **Rationale**: per-model support (`EffortSupport`, `effort::effort_support`) comes from the
  running CLI's reported models; nothing has it when a coordinator is created or changed. FR-006
  filters "where the CLI reports that". A pair the model does not support is handled at launch by
  `effort::effective_level` (the effort is not named, the CLI's default applies), as the spec's edge
  case says.
- **Rejected**: a hard-coded support table in the client: it would drift from the CLI and the
  composer chips do not use one either.

## R5. A failed store of a pick never fails the start

- **Decision**: `DaemonState::keep_picks` logs a failure and the session starts without that pick.
- **Rationale**: FR-003a, clarification 2.
- **Rejected**: reusing `ops::create_record`'s roll-back: correct for an explicit MCP create (the
  caller asked for those picks and gets an error), wrong for a start that must not fail.

## R6. "Current" model from the CLI's report; effort from the stored choice

- **Decision**: add `SessionSummary.reported_model` (from the structured stream's
  `session_model()`, which reads the CLI's `init` and model-change events) and map it to the client
  `Session.reported_model`. Shown model = reported, else stored choice, else "Default". Shown
  effort = stored choice (the session's), else the coordinator's stored value before the session
  exists, else "Default".
- **Rationale**: FR-008 shows what the session runs as its CLI last reported. The client `Session`
  carries only the stored choice today. Claude Code reports the model it runs but no running effort
  level, so for effort the stored choice is the best fact; a composer change updates the stored
  choice and is re-sent in the summary.
- **Rejected**: opening every child's transcript on the coordinator page to read the model (one
  stream per child); showing only the stored choice (shows "Default" for a session that reported
  `claude-opus-…`, contrary to FR-008).

## R7. Workers that take no choice

- **Decision**: a coordinator's `create_worktree` passes its `structured` argument on to
  `CreateOptions.structured` (ignored on this path today); picks are sent only when the start
  resolves as a structured session of a CLI that takes them (`resolve_new_kind`); otherwise
  dropped, and the daemon ignores picks for a terminal session. The row then shows "Default" (no
  stored choice, no report).
- **Rationale**: FR-004a: the start is neither refused nor forced into another kind.
- **Rejected**: refusing `create_worktree` with `not_structured` when a default exists: turns a
  default into a failure.

## R8. Where the worker default is merged

- **Decision**: in `create_worktree_unit` (`crates/micold-daemon/src/orchestrator/coordinator_calls.rs`),
  from the record `authorize_create` already reads, through a pure core function
  `resolve_worker_picks`. `start_task` reaches it through `start_worktree`.
- **Rationale**: the one place that knows the issuing coordinator and both start paths pass
  through; one record read per start gives "the default read when its start was handled, never a
  mix" and "never another coordinator's default".
- **Rejected**: merging in the daemon's MCP layer (`mcp/tools.rs`): it does not know the
  coordinator's record; merging in the client: workers are started by the agent, not the client.

## R9. Changing the choices is a separate request

- **Decision**: new `set_coordinator_choices` (all four values in one step), beside the existing
  `set_coordinator_projects`.
- **Rationale**: each request keeps its own audit action and "same value appends none" rule; the
  dialog in edit mode sends only what changed.
- **Rejected**: widening `set_coordinator_projects` into a general update: changes the meaning and
  audit of a shipped request; one request per value: four audit entries for one dialog save.
