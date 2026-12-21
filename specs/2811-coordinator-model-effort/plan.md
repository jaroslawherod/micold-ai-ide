# Implementation Plan: Choose the model and effort of a coordinator and of its workers

**Branch**: `feat/2811_choose-the-model-and-effort-of-a-coordinator-and` | **Date**: 2026-12-21 |
**Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2811-coordinator-model-effort/spec.md`

## Summary

A coordinator record gains four optional values: its own model and effort, and a default model and
effort for its workers (FR-001). They are set in the "New coordinator" dialog (FR-002) and changed
from the coordinator page by a new user-only request `set_coordinator_choices` (FR-005, FR-007),
validated against the same lists the session chips offer (FR-006), audited (FR-010) and carried in
`CoordinatorView`, so the existing feed pushes them live (FR-009).

The choices reach sessions **at creation**, before the CLI launches, so a session starts on them
rather than being switched after it started. Three link messages that create a session for the
orchestrator (`CoordinatorSessionStart`, `SessionCreate`, `WorkspaceProvision`) gain defaulted
`model` and `effort` fields, sent only to a daemon announcing the new capability
`session-picks/1`; the daemon stores them on the new session record with the existing
`keep_model`/`keep_effort` before the spawn, so the existing launch path (`model::launch_args`,
`effort::effective_level`) applies them, and its existing handling of a refused choice applies
unchanged (FR-003a). A coordinator start reads its own choice from its record on every start path
(FR-003: they all go through `coordinator_runtime::start_in_area`). A worker start
(`create_worktree` and `start_task` both end in `create_worktree_unit`) resolves, once, per value:
the value the call named, else the worker default read from the coordinator record in the same
call (FR-004). `create_session` on an existing unit also applies a named effort, which it drops
today.

Display (FR-008): each child row and the header join the session in the client's snapshot; the
shown model is what the CLI last reported (a new `reported_model` on the session summary, from the
transcript's `session_model`), else the stored choice, else "Default"; the effort is the stored
choice, else "Default" (the CLI reports no running effort level, research R6).

The whole feature ships as one milestone M1 in one PR (ledger D1).

## Technical Context

**Language/Version**: Rust (workspace edition, stable toolchain of `rust-toolchain.toml`);
TypeScript (React Native + Expo web client).

**Primary Dependencies**: existing only: `micold-core` (`structured::model`, `structured::effort`,
`orchestrator::coordinator`, `client_api`, `protocol`), `micold-daemon` (orchestrator, daemon state,
`sqlx` stores), the client's `@micold/protocol` generated types, `ChoiceChip`, i18n catalogs.

**Storage**: the orchestrator's `coordinators` table (PostgreSQL, and SQLite for the single-process
stack): four nullable `TEXT` columns in migration `0026_coordinator_choices.sql` (both dialects).
Session picks stay in the daemon's catalog as today.

**Testing**: `cargo test` (core unit tables, daemon store and service tests, protocol round-trip),
Jest (`apps/client/jest.config.js`, Testing Library), Playwright stack specs
(`apps/client/e2e/stack/`, all three engines) with the fake CLI recording its launch arguments.

**Target Platform**: Linux daemons and orchestrator in Kubernetes pods (kind locally); web client on
Chromium, Firefox, Safari, phone width included.

**Project Type**: web service (orchestrator + daemons) with a web client.

**Performance Goals**: none new: one extra column read per coordinator read, one record read per
worker start (already done by `authorize_create`).

**Constraints**: a stored or defaulted choice never fails or delays a start (FR-003a); no daemon,
pod or node named in any new string (FR-011); an older daemon (protocol 97..122) still works and
starts as today.

**Scale/Scope**: per coordinator, four values; up to the tenant's coordinators and their workers.

## Constitution Check

*Checked before Phase 0, re-checked after Phase 1: all pass, no deviation.*

- [x] **I. Test-First**: every change starts from a failing test at the layer the test strategy
  below names: core table tests for validation and resolution, daemon tests for storage, audit,
  start paths and the daemon's storing of picks, a protocol round-trip test for each changed wire
  message, Jest tests for the dialog, header and rows, and a Playwright stack spec whose fake CLI
  records `--model`/`--effort`.
- [x] **II. Multi-Session**: the choices are per coordinator in the orchestrator store; each worker
  start reads its own coordinator's record (edge case "several coordinators"); a session's picks are
  stored on its own record; nothing is shared between sessions; the values survive restarts.
- [x] **III. Worktree**: no worktree or location changes: sessions start where they start today
  (the coordinator's state area, the worker's worktree or workspace root).
- [x] **IV. Kubernetes, user-owned data**: nothing new runs; the values are columns of the
  orchestrator's existing database; no service outside the cluster.
- [x] **V. TypeScript + RN, Rust core**: every new request, answer and view field is a Rust type
  generated to `packages/protocol/src/generated/client-api.ts`; the values are `ModelName` and
  `EffortLevel` newtypes on the Rust side (an invalid value cannot be stored); every string is an
  i18n key.
- [x] **VI. Browsers**: the Playwright stack spec runs on all three engines; the dialog and header
  are checked at phone width (edge case).
- [x] **VII. Documentation**: `docs/user-guide/coordinators.md` (choosing and changing, what is
  shown) and `docs/user-guide/agent-tools.md` (a coordinator's `create_worktree` and
  `create_session` model and effort, and the worker default) change in the same PR.
- [x] **VIII. Reusable UI**: a shared `SessionChoicePickers` (model + effort `ChoiceChip` pair with
  "Default") goes in `apps/client/src/components/` and is used by the dialog for both pairs; the
  option lists move out of `SessionChoiceChips.tsx` into a shared module both use, so the composer
  chips and the new pickers offer the same lists from one place.

## Project Structure

### Documentation (this feature)

```text
specs/2811-coordinator-model-effort/
├── spec.md
├── plan.md               # this file
├── research.md           # R1-R9
├── data-model.md         # coordinator choices, worker start resolution, wire fields
├── quickstart.md         # validation run
├── contracts/
│   ├── client-api.md     # create_coordinator, set_coordinator_choices, CoordinatorView, Session
│   ├── link-protocol.md  # session-picks/1, the three create messages, SessionSummary
│   └── mcp-tools.md      # create_worktree / create_session / start_task for a coordinator
└── tasks.md              # next unit
```

### Source code (new files marked NEW)

```text
crates/micold-core/src/
├── orchestrator/coordinator.rs     # CoordinatorChoices, SessionPicks, resolve_worker_picks
├── orchestrator/store.rs           # CoordinatorStore::set_choices; in-memory double
├── structured/model.rs             # (reuse) MODEL_SHORTCUTS, ModelName, ModelChoice
├── structured/effort.rs            # (reuse) EFFORT_LEVELS, EffortLevel, EffortChoice
├── client_api/messages.rs          # CreateCoordinator.choices, SetCoordinatorChoices,
│                                   #   CoordinatorRow/View.choices, Session.reported_model
├── client_api/classify.rs          # SetCoordinatorChoices user-only
├── protocol/messages.rs            # defaulted model/effort on 3 create messages;
│                                   #   SessionSummary.reported_model
├── protocol/version.rs             # PROTOCOL_VERSION 122 -> 123 (MIN stays 97)
└── work_order.rs                   # CAP_SESSION_PICKS = "session-picks/1"
crates/micold-daemon/
├── migrations/postgres/0026_coordinator_choices.sql   # NEW
├── migrations/sqlite/0026_coordinator_choices.sql     # NEW
└── src/
    ├── orchestrator/db/coordinators.rs     # read/write the 4 columns; set_choices
    ├── orchestrator/tokens.rs              # create with choices; set_coordinator_choices + audit
    ├── orchestrator/ws.rs                  # route SetCoordinatorChoices
    ├── orchestrator/coordinator_runtime.rs # start_in_area / AreaAsk::Start carry own choice
    ├── orchestrator/coordinator_calls.rs   # create_worktree_unit resolves worker picks;
    │                                       #   create_session applies effort too
    ├── orchestrator/start_flow.rs          # StartOps::start_session takes SessionPicks
    ├── orchestrator/link_start.rs          # passes picks into CreateOptions / provision
    ├── orchestrator/directory.rs           # CreateOptions.picks; sends only with session-picks/1
    ├── server.rs                           # 3 handlers store picks before the spawn
    ├── state.rs                            # keep_picks (never fails a start); reported_model
    └── orchestrator_link/mod.rs            # announce session-picks/1
apps/client/src/
├── components/SessionChoicePickers.tsx     # NEW shared model + effort picker pair
├── features/transcript/sessionChoices.ts   # NEW: MODEL_SHORTCUTS, EFFORT_LEVELS, labels (moved)
├── features/transcript/SessionChoiceChips.tsx  # imports the moved lists
├── features/coordinators/NewCoordinatorDialog.tsx  # two picker pairs; create and edit
├── features/coordinators/CoordinatorPage.tsx       # header: coordinator and workers' choices
├── features/coordinators/ChildrenPane.tsx          # ChildLine: worker's model and effort
├── features/coordinators/child.ts                  # shownChoice(session, stored) helper
└── i18n/en.json, pl.json
packages/protocol/src/{api.ts, mock/index.ts, generated/client-api.ts}
apps/client/tests/coordinators/*.test.tsx; apps/client/e2e/stack/coordinators.spec.ts
docs/user-guide/coordinators.md, docs/user-guide/agent-tools.md
```

**Structure Decision**: the existing core / daemon / client split; no new crate or package.

## Design

### D1. The record and its storage (FR-001)

`CoordinatorChoices { model, effort, worker_model, worker_effort }`, each `Option<ModelName>` /
`Option<EffortLevel>` (`None` = "Default"), is a field of `CoordinatorRecord`
(`crates/micold-core/src/orchestrator/coordinator.rs`). Migration 0026 adds four nullable columns to
`coordinators`; a coordinator created before it reads all `NULL`, so it behaves as today (edge
case). `CoordinatorStore` gains `set_choices(id, choices) -> ChoicesChange { before, after, name }`
written in one statement (last write wins, edge case "two users"); `create` takes the choices with
`NewCoordinator`.

### D2. Validation (FR-006, SC-006)

One core function `CoordinatorChoices::parse(wire)` checks each named value: a model must be one of
`structured::model::MODEL_SHORTCUTS`, an effort one of `structured::effort::EFFORT_LEVELS`. Anything
else, or a malformed value, is refused `invalid_choice` with a reason naming the field; nothing is
written. These are the lists the session chips offer today (research R3). No per-model effort
filtering: nothing reports a model's supported levels before a session of it runs (research R4);
a stored pair the model does not support is handled at launch by `effective_level` (FR-003a).

### D3. Create and change (FR-002, FR-005, FR-007, FR-010)

- `RequestBody::CreateCoordinator` gains `choices: Option<CoordinatorChoicesWire>` (defaulted;
  absent = all "Default", exactly today's behaviour).
- New `RequestBody::SetCoordinatorChoices { coordinator, choices }` replaces all four values in one
  step; answered `coordinator` (`CoordinatorRow`, now with `choices`). User-only: added to the
  owner/operator list in `client_api/classify.rs`; a viewer is refused `forbidden` before the
  handler. No MCP tool or link message carries it (FR-007).
- `TokenService::set_coordinator_choices` (tokens.rs): validate, write, and when the values changed
  append one audit entry `coordinator.choices_set` with detail `before=<4 values> after=<4 values>`
  and notify the runtime feed; the same values append nothing (FR-010). Create appends its
  `coordinator.created` entry as today, its detail now also naming the non-default choices.
- A change never touches a running session (FR-005): the request only writes the record.

### D4. The coordinator's own session (FR-003, FR-003a, FR-004a)

`coordinator_runtime::start_in_area` is the one place every coordinator start goes through (first
start, "Start again", recovery and the dedicated pod's starts in `coordinator_hooks.rs`); it already
holds the `CoordinatorRecord`. `AreaAsk::Start` gains `model` and `effort` from
`record.choices`, and `into_message` puts them on `ClientMsg::CoordinatorSessionStart` when the
daemon announced `session-picks/1` (otherwise `Default`, start as today). The daemon's handler
(`server.rs`, after `start_coordinator_session` created the structured session and before
`spawn_session_start`) calls `DaemonState::keep_picks`. A restore restarts through the same path and
reads the record afresh.

### D5. Workers (FR-004, FR-004a, US3.3, concurrency edge cases)

- `create_worktree_unit` (coordinator_calls.rs) already reads the coordinator record once in
  `authorize_create`. It reads optional `model` and `effort` from the call's arguments (already in
  the `create_worktree` schema via `session_parameter_properties`, today ignored on this path) and
  resolves with the pure core function `resolve_worker_picks(named, &record.choices)`: per value,
  a named value wins (an explicit `"default"` included: it means the CLI's own and is not replaced),
  an absent one takes the worker default, else none (data-model *Worker start*: the named input is
  `Option<ModelChoice>`/`Option<EffortChoice>`). The resolved `SessionPicks` go to
  `StartOps::start_session(daemon, worktrees, &picks)`. `start_task` reaches the same function, so
  it starts on the default read when its start is handled (US3.3).
- `create_worktree_unit` also reads the call's optional `structured` (ignored on this path today)
  and passes it to `CreateOptions.structured`, so a worker started explicitly as not structured is
  created as a terminal session, not forced into structured (FR-004a).
- `LinkStartOps` passes the picks into `CreateOptions` (single repository, `SessionCreate`) or the
  `WorkspaceProvision` message (several repositories). `directory.rs` sends them only to a daemon
  announcing `session-picks/1`, and only when the session resolves as structured
  (`resolve_new_kind` over the provider and `structured`); otherwise they are dropped and the start
  goes ahead as today (FR-004a).
- The daemon handlers for `SessionCreate` and `WorkspaceProvision` call `keep_picks` after the
  record is created and before the spawn, only for a structured session.
- `create_session` on an existing unit (coordinator_calls.rs `serve_tool`) keeps its live model
  switch and also applies a named `effort` with `set_effort` (it is dropped today), so "a value named
  for the worker replaces the default for that value only" holds on this path too (US2.2).

### D6. Storing picks on the daemon (FR-003a)

`DaemonState::keep_picks(session, &ModelChoice, &EffortChoice)` wraps the existing `keep_model` and
`keep_effort` (state.rs). Unlike `ops::create_record` (which rolls back a session whose picks were
not stored, for the MCP's explicit create), a failure here is logged and the session starts without
the pick: a stored choice never fails a start. The launch path is unchanged: `model::launch_args`
emits `--model`, `effort::effective_level` drops an effort the model is known not to support, and a
model the CLI refuses shows its refusal in the session as today.

### D7. What is shown (FR-008, FR-009, SC-005)

- `SessionSummary` gains a defaulted `reported_model: Option<String>`: the daemon fills it from the
  structured stream's `session_model()` (transcript/mod.rs), and the orchestrator maps it onto the
  client `Session.reported_model`. A change of the running model (composer chip, CLI report) already
  re-sends the summary, so the row updates without a reload.
- Client helper `shownChoice(session, stored)` in `features/coordinators/child.ts`: model =
  `session.reported_model ?? session.model ?? stored.model ?? "Default"`; effort =
  `session.effort ?? stored.effort ?? "Default"`. A non-structured session shows "Default"
  (FR-004a).
- `ChildLine` (ChildrenPane.tsx) joins `child.session` with `snapshot.sessions`.
- The page header (CoordinatorPage.tsx) shows the coordinator's current values (its
  `runtime.session` joined the same way, the record's own choice before the session reports) and
  the workers' default (from `CoordinatorView.choices`). An owner or operator (`useMayChange`) gets
  an edit action that opens the dialog in edit mode; a viewer sees the values only.
- Live: `CoordinatorView.choices` rides the existing `Changes` feed (the runtime notify that
  `set_coordinator_choices` fires), so every open page shows the last stored change.
- Phone width: the values wrap under the header title and inside the row's second line; the
  dialog's pickers are `ChoiceChip`s in a wrapping row (no horizontal scroll).

### D8. The dialog (FR-002, FR-006)

`NewCoordinatorDialog` gets a "Coordinator" and a "Workers" `SessionChoicePickers` pair, each preset
to "Default" (or the coordinator's values in edit mode). Create sends `choices` with
`createCoordinator`; edit sends `setCoordinatorProjects` when the projects changed and
`setCoordinatorChoices` when the choices changed. A refusal shows in the dialog's existing failure
line.

### D9. Wire compatibility

`PROTOCOL_VERSION` 122 → 123 with a doc line in `protocol/version.rs`; `MIN_COMPATIBLE` stays 97.
The new fields are trailing and `#[serde(default)]`, as `SessionSummary.binding_notice` (114 → 115)
and `WorkOrder.tracker` (112 → 113) were; the orchestrator sends non-default picks only to a daemon
announcing `session-picks/1`. A protocol round-trip test covers each changed message on both wires.

## Requirement coverage

| Requirement | Where |
|---|---|
| FR-001 | D1; data-model *Coordinator choices*; migration 0026 |
| FR-002 | D3, D8; contracts/client-api.md `create_coordinator` |
| FR-003 | D4; contracts/link-protocol.md `CoordinatorSessionStart` |
| FR-003a | D6; research R5 |
| FR-004 | D5; data-model *Worker start*; contracts/mcp-tools.md |
| FR-004a | D5, D7; research R7 |
| FR-005 | D3, D7; contracts/client-api.md `set_coordinator_choices` |
| FR-006 | D2, D8; research R3, R4 |
| FR-007 | D3 (classify.rs; no tool) |
| FR-008 | D7; research R6 |
| FR-009 | D7 (feed, summary re-send) |
| FR-010 | D3 |
| FR-011 | i18n strings reviewed in the dialog, header and row tests (no daemon/pod/node word) |
| SC-001..006 | Test strategy rows below |

## Test strategy

| Layer | What it proves | Requirements |
|---|---|---|
| Core unit (`micold-core`) | `CoordinatorChoices::parse` refuses a value outside the lists or malformed; `resolve_worker_picks` table (named / explicit `"default"` / absent with and without a worker default, per value); `NewCoordinator` with choices | FR-004, FR-006, SC-006 |
| Core protocol round-trip (`crates/micold-core/tests/protocol_roundtrip.rs`) | the three create messages and `SessionSummary` with and without the new fields, both wires; client-api requests and views | D9 |
| Daemon store (`db/coordinators.rs` tests, SQLite) | four values round-trip, survive reopen, old rows read "Default", last write wins | FR-001 |
| Daemon service (`tokens.rs` tests) | create/set with audit entry once per change, none for unchanged or refused; viewer refused (`classify.rs` table) | FR-005, FR-007, FR-010 |
| Daemon orchestrator (`coordinator_runtime.rs`, `coordinator_calls.rs` tests with the fake directory / `StartOps`) | every start path sends the record's own choice; worker start sends resolved picks; `start_task` reads the default at its start; another coordinator's default never leaks; no picks to a daemon without `session-picks/1`; `structured: false` starts a terminal session and ignores `model`, `effort` and the worker default; `create_session` applies effort | FR-003, FR-004, FR-004a, SC-001, SC-002, SC-003 |
| Daemon state (`server.rs` / `state.rs` tests) | picks stored before the spawn; a failure to store still starts; a terminal session ignores picks; `reported_model` filled from the stream | FR-003a, FR-004a, FR-008 |
| Existing suites unchanged | no-choice starts identical to today | SC-004 |
| Client Jest (`apps/client/tests/coordinators/`) | dialog pickers (lists, Default preset, create and edit payloads, refusal shown); header and rows show `shownChoice`; live update from a snapshot change; viewer sees no edit action; `shownChoice` table | FR-002, FR-005, FR-006, FR-008, FR-009, SC-005 |
| Playwright stack (`e2e/stack/coordinators.spec.ts`, three engines, phone width) | create with choices → fake CLI launched with `--model`/`--effort`; worker started by the coordinator gets the default; change of the worker default leaves the running worker; page shows values | SC-001, SC-002, SC-003, SC-005, edge case phone width |
| Geometry gate (same Playwright spec, 390 px viewport) | the header's values and the row's model/effort line are inside the viewport; the dialog's scroll width equals its client width (no horizontal scroll) | edge case phone width |
| quickstart §B visual pass | header, rows and dialog look right on three engines and at phone width | FR-002, FR-008 |
| quickstart.md | manual walk-through on the kind stack | all user stories |

## Milestones

One milestone, M1, one PR (ledger D1): every task of tasks.md.

## Risks

- A daemon older than protocol 123 gets no picks: its sessions start on the CLI defaults. Accepted:
  FR-003a says a choice never fails a start; the user guide notes it.
- `reported_model` is the transcript's model (a full id such as `claude-opus-…`), which differs from
  the shortcut the user picked; the row shows the reported one, per FR-008.

## Complexity Tracking

No violation to justify.
