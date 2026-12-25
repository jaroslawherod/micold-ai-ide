# Implementation Plan: Default models for coordinators and workers in Settings

**Branch**: `claude/project-thread-en96qp` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2992-default-models-settings/spec.md`

## Summary

The orchestrator stores two values per tenant, the default model of coordinators and of workers, in a
new table. Settings changes one at a time with a new user-only request, and every open client gets the
pair through the snapshot and its feed. At a start, a model still at "Default" after #2811's own
resolution takes the matching Settings default; from there the pick travels exactly as #2811's picks do.
**No daemon, link message or daemon protocol changes.** The client gets a "Coordinators" section in
Settings and names the default behind the word "Default" where #2811 shows it.

One milestone M1, one PR.

## Technical Context

**Language/Version**: Rust (stable toolchain of `rust-toolchain.toml`); TypeScript (React Native + Expo).

**Primary Dependencies**: existing only: `micold-core` (`coordination::coordinator`,
`sessions::structured::model`, `platform::client_api`), `micold-orchestrator` (`TokenService`, `sqlx`
stores, the feed), `@micold/protocol`, `ChoiceChip`, `SettingsCard`, `AppBanner`, the i18n catalogs.

**Storage**: the orchestrator's database (PostgreSQL, or SQLite in the single-process stack): new table
`default_models`, migration `0039_default_models.sql` in both dialects.

**Testing**: `cargo test` (core tables, stores, orchestrator with a real daemon over sockets), Jest,
Playwright (`apps/client/e2e`, Chromium, Firefox and WebKit on the mock).

**Target Platform**: Linux pods; web client on Chromium, Firefox and Safari, phone width included.

**Project Type**: web service (orchestrator and daemons) with a web client.

**Performance Goals**: none new: one indexed read of at most two rows per start and per feed refresh.

**Constraints**: a default never fails or delays a start (FR-009); no daemon, pod or node in a new text
(FR-014); with both at "Default" every start is as before (FR-008).

**Scale/Scope**: two values per tenant.

## Constitution Check

*Checked before research and again after design: all pass, no deviation.*

- [x] **I. Test-First**: every change starts from a failing test at the layer *Test strategy* names. End
  to end: a real orchestrator with a real daemon over real sockets, whose recorded launch arguments show
  the model, and a browser spec on three engines. A shared vector ties the browser's mock to the real
  resolution, so the mock cannot drift from it.
- [x] **II. Multi-Session**: the pair is tenant state in the orchestrator's store. A session's model is
  resolved once and stays on its own record; nothing is shared between sessions.
- [x] **III. Worktree**: no worktree or location change.
- [x] **IV. Kubernetes, user-owned data**: one table in the existing database; nothing new runs and
  nothing leaves the cluster.
- [x] **V. TypeScript + RN, Rust core**: new wire types are generated from Rust. The role is an enum and
  a named model a `ModelName`; every text is an i18n key.
- [x] **VI. Browsers**: the Playwright spec runs on all three engines, at desktop and phone width.
- [x] **VII. Documentation**: `docs/user-guide/coordinators.md`, `agent-tools.md` and the two MCP tool
  descriptions change in the same PR.
- [x] **VIII. Reusable UI**: the model chip of `SessionChoicePickers` is extracted as `ModelPicker` and
  used by the dialog and by Settings; no new kind of widget.
- [x] **IX. Standard layout**: files go to the existing `coordination`, `platform` and `sessions` domains.

## Project Structure

### Documentation (this feature)

```text
specs/2992-default-models-settings/
├── spec.md
├── plan.md                    # this file
├── research.md                # R1-R9
├── data-model.md              # the table, resolution, what is shown
├── quickstart.md              # validation run
├── contracts/client-api.md    # set_default_model, snapshot and feed
└── tasks.md                   # next unit
```

### Source code (new files marked NEW)

```text
crates/micold-core/src/
├── coordination/coordinator.rs          # SessionPicks::or_model; DefaultModels
├── platform/client_api/messages.rs      # SetDefaultModel, DefaultModelRole, DefaultModelsWire, Snapshot.default_models, ChangeKind::DefaultModels
├── platform/client_api/{classify,diff}.rs
└── platform/mcp/tools.rs                # two descriptions
crates/micold-orchestrator/
├── migrations/{postgres,sqlite}/0039_default_models.sql                # NEW
├── src/coordination/default_models_store.rs                            # NEW
├── src/trackers/tokens.rs               # default_models, set_default_model (audit, notify)
├── src/platform/ws.rs                   # routes the request
├── src/fleet/directory.rs               # the pair in the snapshot
├── src/coordination/coordinator_runtime.rs   # start_in_area
├── src/coordination/coordinator_calls.rs     # worker_session, serve_queue
├── src/coordination/{board_sessions,queue}.rs # replace
├── src/coordination/holds.rs            # match arm only
├── tests/orchestrator/ws_default_models.rs                             # NEW
└── tests/fixtures/orchestrator/{postgres,sqlite}/v0039.sql             # NEW
packages/protocol/
├── src/{types,wire,order,api}.ts, src/real/RealOrchestratorApi.ts, src/mock/index.ts, src/generated/
└── tests/vectors/default-models.json                                   # NEW
apps/client/
├── src/features/coordination/DefaultModelsSettings.tsx                 # NEW the section's content
├── src/features/coordination/CoordinatorModels.tsx                     # NEW the two lines of the view
├── src/features/coordination/{CoordinatorPage,NewCoordinatorDialog}.tsx, child.ts
├── src/features/sessions/transcript/{SessionChoicePickers.tsx,sessionChoices.ts}
├── src/features/platform/settings/SettingsPage.tsx
├── src/i18n/{en,pl}.json
└── e2e/default-models.spec.ts                                          # NEW
docs/user-guide/{coordinators,agent-tools}.md
```

**Structure Decision**: the existing core / orchestrator / client split; no new crate or package.

## Design

### D1. Storage (FR-001)

Table `default_models` and `SqlDefaultModelsStore` as in [data-model.md](data-model.md), bound to the
tenant as `SqlCoordinatorStore` is and held by `TokenService` beside it. `read()` gets both values in one
statement. `set(role, model)` locks the row in its transaction and returns the values before and after,
as `set_choices` does: two roles are two rows, so changes to different defaults are both kept, and the
last write of one role wins. A new or upgraded installation has no rows, which reads as "Default" twice.

### D2. The request (FR-002, FR-003, FR-010, FR-011)

`set_default_model { role, model }` ([contract](contracts/client-api.md)) changes one value.
`classify.rs` makes it `Access::Write`: owner and operator; a viewer is refused `forbidden` before the
handler. No MCP tool and no link message carries it, so no coordinator or worker can send it.
`TokenService::set_default_model` accepts `"default"` or one of `MODEL_SHORTCUTS` and refuses anything
else `invalid_choice`. After the commit of a *changed* value it appends one audit entry
`default_model.set`, target the role, detail `before=<v> after=<v>`, and notifies
`coordinator_runtime.changes()`, which already wakes the feed. An unchanged value does neither.

### D3. The pair in the snapshot and feed (FR-012, FR-013)

`Snapshot.default_models: Option<DefaultModelsWire>`, absent until it was read once. `directory.rs`
reads it beside `coordinator_views()`; a failed read keeps the last one, as for the other lists.
`diff.rs` sends `ChangeKind::DefaultModels` with both values when they differ; `wire.ts` and `order.ts`
apply it. Every signed-in user of the tenant gets it, a viewer too (FR-013). Another tenant never does:
the store is bound to the tenant.

### D4. Coordinator starts (FR-004, FR-006, FR-007, FR-009)

All of them go through `coordinator_runtime::start_in_area`, which already does blocking store work
before it asks the daemon. The pair is read there and
`picks = record.choices.own.or_model(&defaults.coordinator)`. That is the place where #2811 applies the
coordinator's own choice, so first start, "Start again", recovery and restore are covered, a retried
start resolves like any new start (spec *Edge Cases*: a coordinator's start is handled when its session is
started; a test changes the default between the request and the pod coming up and expects the later
value), and a session that is resumed or found `occupied` is untouched.

### D5. Worker starts (FR-005, FR-006, FR-007, FR-009)

`or_model` fills in the *workers' level* before `WorkerSession::resolve`, which stays as it is: a named
model still wins, an explicit `"default"` stays the CLI's, and `structured: false` takes nothing.

| Start path | Where the default is read |
|---|---|
| `create_worktree`, shared machine | the blocking closure that builds `CallEnv`; a new field `worker_model: ModelChoice`, used by `worker_session` |
| `create_worktree`, own pod | the blocking closure of `start_own_worktree`, beside `authorize_create` |
| `start_task` and auto-start (`start_tick`), own pod | the first closure of `serve_queue`, where the record is read |
| `start_task` and auto-start, shared machine | `start_worktree`, that is, the first row |

A pod's resolved picks are already stored on its `worker_pods` row, so a start that waits for its
machine or is repeated keeps them.

**Replacement** (`board_sessions::replace`): with the replaced session known, its model and effort, as
today, also when its model is the CLI's default. With it unknown, the new
`SessionsEnv.worker_model: &dyn Fn(&str) -> ModelChoice` gives the coordinator's worker model, else the
Settings default; the effort stays `Default`. `queue::sessions_looked_at` supplies the closure.

A failed read of the pair logs a warning and counts as "Default": it never fails a start. A model the
CLI refuses, and a daemon without `session-picks/1`, are handled below this layer as in #2811.

### D6. Settings (FR-002, FR-003, FR-010, FR-012)

A new section `coordinators` after `projects` in `SettingsPage.tsx`: one `SettingsCard` "Default models"
whose `description` says that a change applies to sessions started afterwards and that a choice made for
a coordinator or worker wins. In it are two `ModelPicker` chips, "Coordinators: Opus" and
"Workers: Default".

- `ModelPicker` is the model half of `SessionChoicePickers`, extracted: the same `modelValues` list,
  which also keeps a stored name that is no longer offered.
- A chip shows the snapshot's value only, never the pick. A pick sends the request; the chips are
  disabled while it runs, and the feed brings the new value. A refused or unsent pick therefore leaves
  the value in force on show, and `AppBanner tone="error"` says that it was not saved and why.
- Until the pair was read the chips are disabled, not shown as "Default".
- A viewer keeps the read-only notice; `SettingsSections` is not rendered for one.

### D7. The coordinator view and dialog (FR-013)

- `defaultLabel(t, named)` in `sessionChoices.ts`: "Default (Opus)" where the Settings default is named,
  else "Default". One i18n key, `model.defaultNamed`.
- `CoordinatorModels` takes the two #2811 lines out of `CoordinatorPage` with their `testID`s, so the
  view can move. What it shows is in data-model.md *What is shown*. Two changes from #2811: a session
  counts only while `runtime.state` is `running`, so an ended session's model is not shown; and while it
  runs, a session with no known model reads plain "Default".
- `NewCoordinatorDialog` passes the matching default to each `SessionChoicePickers`, which names it on
  the chip and on the menu's "Default" item. It passes as a prop because the dialog renders in a portal.
- Worker rows (`shownChoice` on a child) are unchanged.

### D8. PR #2990 (the coordinator desk)

**Outcome: #2990 merged first (668a81a97); the second row holds.** Its header kept #2811's two lines, so
`CoordinatorModels` takes their place there, and the phone's rule for hiding them is unchanged.

#2990 was open at 3c2f17c24. It deletes `CoordinatorPage.tsx` and shows no model yet; it keeps
`NewCoordinatorDialog`, `child.ts` and `SettingsPage`. Everything but the placement of
`CoordinatorModels` is the same on either base.

| Lands first | What this feature does |
|---|---|
| this PR | `CoordinatorModels` is rendered in `CoordinatorPage`. #2990 then merges `main`: it deletes the page and renders the component in `desk/DeskHeader.tsx` under the projects line, at every width. The orchestrator tells that PR's thread at our merge |
| #2990 | this branch merges `main` and does that placement itself. The view's Jest test renders `DeskHeader`, and the Playwright spec uses the desk's helpers (`signInToDesk`, `coordinator-edit` in `desk-menu`). `scripts/e2e/e2e-desk-browser.mjs` (kind row L26) also picks a default in Settings first and expects it in the first coordinator's header |

Check which case holds when implementation starts and again before the PR is marked ready. A conflict is
also likely in `docs/user-guide/coordinators.md` and `tokens.rs` imports; both are textual.

### D9. Documentation (FR-015)

`coordinators.md`, *Choosing the model and effort*: the two defaults, the order (named for the worker,
the coordinator's choice, Settings, the AI CLI) and when a change takes effect; its sentence "Default
(the AI CLI's own)" is false once a default is set and is rewritten. `agent-tools.md`: what an unnamed
`model` means in `create_worktree` and `start_task`. `tools.rs`: the descriptions of the same two tools
add that with no default of the coordinator's own, the model is the Settings default.

### UI design rules

From the `ui-design` skill, `docs/development/ui-design-rules.md`:

- **R-CARD-1** (*Cards*): one card, one `titleMedium` heading, by `SettingsCard`.
- **R-CHIP-1** (*Chips*), **R-DENS-1** (*Density*): the existing `ChoiceChip`; a label never wraps; check
  the 40 px touch target.
- **R-STATE-2**, **R-STATE-3** (*Empty, loading and error states*): chips disabled until the pair is
  read; a failed save is an `AppBanner` above the chips' card, not a bare text line.
- **R-SPACE-1/2** (*Spacing scale*): the chip row wraps with `spacing.sm`.
- **R-TYPE-1/2/4** (*Type scale and roles*): help text and view lines are secondary (`caption`, muted).
- **R-PRIN-3** (*Principles*): no primary button; a pick is stored at once.
- **R-COLOR-2/4** (*Colour roles*), **R-THEME-1** (*Light and dark*): theme roles only; an error has an
  icon and words.
- **Narrow**: chips stack by wrapping; the index is the existing chip strip; no horizontal scroll at
  390 px, in Polish and right to left too.

No deviation, so no approval is needed. The mockup's settings and dialog boards (`layout-1.html`) cover
the change. The PR shows before/after screenshots at 1280 and 390 px, light and dark.

## Requirement coverage

| Requirement | Where |
|---|---|
| FR-001 | D1; data-model *Stored values* |
| FR-002 | D2, D6 |
| FR-003 | D2, D6; contracts/client-api.md |
| FR-004 | D4; data-model *Model of a start* |
| FR-005 | D5; data-model *Model of a start* |
| FR-006 | D4, D5 (`or_model` touches the model only) |
| FR-007 | D4, D5 (read at each start; the request reaches no session) |
| FR-008 | D1, D5; existing start tests unchanged |
| FR-009 | D5, last paragraph |
| FR-010, FR-011 | D2 |
| FR-012 | D3, D6 |
| FR-013 | D3, D7, D8 |
| FR-014 | D6, D7, *UI design rules* |
| FR-015 | D9 |
| SC-001..SC-007 | *Test strategy* |

## Test strategy

| Layer | What it proves | Covers |
|---|---|---|
| Core unit (`coordinator.rs`), over the shared vector `default-models.json` | every combination of named, coordinator's own choice, Settings default and CLI; explicit `"default"`; the effort is never touched; both "Default" changes nothing | FR-004..006, FR-008, SC-002 |
| Core (`classify.rs`, `diff.rs`, `client_api_vectors.rs`) | write access, a viewer refused; the change is sent only when the pair differs and `apply` rebuilds it; wire vectors | FR-010, FR-012 |
| Store (`default_models_store.rs`; SQLite, and PostgreSQL in the store suite), migration fixture v0039 | absent reads as "Default"; values survive reopening; each role on its own; two tenants apart; before and after | FR-001 |
| Service (`tokens.rs`) | one audit entry per change; none when unchanged or refused; a name outside the list refused | FR-003, FR-011, SC-006 |
| Orchestrator with fakes (`coordinator_calls.rs`, `worker_pods.rs`, `board_sessions.rs`, and for the coordinator's own pod `coordinator_hooks.rs` / `coordinator_runtime.rs`: default changed between request and pod up, later value taken, FR-004, FR-007) | each row of D5; a pod's start keeps its picks over a later change; the three cases of a replacement; a terminal worker takes none; a failed read still starts | FR-005, FR-007, FR-009, SC-001 |
| **End to end**: `ws_default_models.rs`, real orchestrator and daemon over real sockets, the stand-in CLI recording its arguments | set both defaults over `/api/ws`; the coordinator launches with `--model opus` and its worker with `--model haiku`; after a change the running ones are not relaunched and the next worker takes the new one; an own choice wins; back to "Default" launches without `--model`; values are there after a restart of the orchestrator; a second socket gets the change; a viewer is refused | US1-US3, FR-001, FR-007, FR-012, SC-001, SC-003, SC-005 |
| Jest | Settings: lists, stored but unlisted name, pick sends one role, failure keeps the value and shows the banner, disabled until read, viewer sees none. `CoordinatorModels`: every row of *What is shown*, and live. Dialog labels | FR-002, FR-003, FR-012, FR-013 |
| **Playwright** `default-models.spec.ts`, three engines, plus 390 px, keyboard and RTL | pick both defaults in Settings, create and start a coordinator, see its session on that model; change the default: the running one still shows its own, the dialog names the new one | US4, SC-005, SC-007, edge case *Browsers and phones* |
| **Frame vectors** `default-models-frames.json`: set each role, reset to `"default"`, `invalid_choice`, the `default_models` answer, the pushed change and the snapshot field; replayed against the real orchestrator over `/api/ws`, through `RealOrchestratorApi` (request sent; answer, change and snapshot decoded), and against the mock | the client and the orchestrator agree on the wire | FR-002, FR-010, FR-012, SC-007 |
| i18n catalog check, client lint, `ui-review`, docs build, a `tools.rs` assertion that both tool descriptions name the Settings default | texts translated with no daemon, pod or node wording, theme tokens only, guide and descriptions true | FR-014, FR-015 |
| Existing start suites | unchanged and green | FR-008, SC-004 |

Besides `default-models.json`, `tests/vectors/default-models-frames.json` (NEW) is replayed by the
orchestrator's `/api/ws` contract test, a client test through `RealOrchestratorApi` and the mock's
contract test.

**SC-007 is met by a chain, an accepted limit.** Playwright runs against the mock on every engine (no
three-engine setup with a real orchestrator exists), the socket test runs the real path below the API,
and the frame vectors join the two. The vector
`default-models.json` is read by the core test and by the mock's contract test, as
`board-scenarios.json` is for the board. When #2990 lands first, row L26 adds the whole path in Chromium
on the kind stack. Reasons and alternatives: research R8.

## Milestone

**M1, the whole feature, one PR** (closes #2992). Order: core types, resolution and vector; store and
migration; request, feed and start paths with the socket test; protocol package and mock; client; docs.
About 1,200 changed lines with tests, generated code and fixtures. No part is useful alone: US1 to US3
need both ends, and US4 is small.

## Complexity Tracking

None.
