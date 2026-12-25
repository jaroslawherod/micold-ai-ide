# Data model: Choose the model and effort of a coordinator and of its workers

## Coordinator choices (FR-001)

Part of `CoordinatorRecord` (`crates/micold-core/src/orchestrator/coordinator.rs`).

| Field | Type | "Default" | Validation |
|---|---|---|---|
| `model` | `Option<ModelName>` | `None` | one of `MODEL_SHORTCUTS` |
| `effort` | `Option<EffortLevel>` | `None` | one of `EFFORT_LEVELS` |
| `worker_model` | `Option<ModelName>` | `None` | one of `MODEL_SHORTCUTS` |
| `worker_effort` | `Option<EffortLevel>` | `None` | one of `EFFORT_LEVELS` |

- Wire form `CoordinatorChoicesWire` (client API): the same four fields as `Option<String>`, absent
  or `null` = "Default". Parsed by `CoordinatorChoices::parse`; a refused value is
  `invalid_choice` naming the field, nothing written (FR-006).
- Storage: four nullable `TEXT` columns on `coordinators` (`model`, `effort`, `worker_model`,
  `worker_effort`), migration `0038_coordinator_choices.sql` in `migrations/postgres/` and
  `migrations/sqlite/`. Existing rows read `NULL`: as today.
- Writes: at create (with the record), and by `set_choices`, which replaces all four in one
  statement and returns the values before and after. Last write wins.
- Audit (FR-010): action `coordinator.choices_set`, token = coordinator id, detail
  `before=model:<v|default>,effort:…,worker_model:…,worker_effort:… after=…`; appended only when
  before ≠ after.

## Session picks

`SessionPicks { model: ModelChoice, effort: EffortChoice }` (`structured::model::ModelChoice`,
`structured::effort::EffortChoice`): what one session start carries. `Default` for a value adds
nothing to the start.

## Worker start (FR-004)

`resolve_worker_picks(named: NamedPicks, record: &CoordinatorChoices) -> SessionPicks`, pure, where
`NamedPicks { model: Option<ModelChoice>, effort: Option<EffortChoice> }` keeps "not named"
(`None`, argument absent) apart from an explicit `"default"` (`Some(Default)`, the CLI's own):

| named value | worker default | result |
|---|---|---|
| `Some(Named(x))` | any | `Named(x)` |
| `Some(Default)` (explicit `"default"`) | any | `Default` |
| `None` (absent) | `Some(d)` | `Named(d)` |
| `None` (absent) | `None` | `Default` |

Applied per value independently (model and effort). Resolved once per start, from the record read
in that start.

## Coordinator start (FR-003)

`SessionPicks { model: record.model, effort: record.effort }`, read from the record at each start.

## Wire additions

| Message | Added | Notes |
|---|---|---|
| `RequestBody::CreateCoordinator` | `choices: Option<CoordinatorChoicesWire>` | defaulted |
| `RequestBody::SetCoordinatorChoices` (new) | `coordinator`, `choices` | user-only |
| `CoordinatorRow`, `CoordinatorView` | `choices: CoordinatorChoicesWire` | always present |
| client `Session` | `reported_model: Option<String>` | skipped when absent |
| `ClientMsg::CoordinatorSessionStart`, `SessionCreate`, `WorkspaceProvision` | `model: ModelChoice`, `effort: EffortChoice` | trailing, defaulted; non-default only with `session-picks/1` |
| `SessionSummary` | `reported_model: Option<String>` | trailing, defaulted |

## Shown values (FR-008), client

`shownChoice(session?, stored)`: model = `session.reported_model ?? session.model ?? stored.model ??
Default`; effort = `session.effort ?? stored.effort ?? Default`. For a child row `stored` is empty
(the session's own record holds its picks); for the header's coordinator it is the record's own
choice; the workers' default is shown as stored.
