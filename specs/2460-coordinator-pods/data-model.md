# Data model: coordinator pods and state area (#2460, Refs #2453)

Orchestrator state (never lost) is in the SQL store; daemon state (may be lost) is on the daemon's volume.
M12a's `coordinators` and `coordinator_projects` tables (#2451, migration 0018) are read, never altered.

## Orchestrator store, migration `0019_coordinator_runtime.sql` (SQLite and PostgreSQL)

Number taken at implementation time: the next free one after M12a's (R1). PostgreSQL text columns `COLLATE "C"`
like 0016 to 0018. Fixtures `tests/fixtures/orchestrator/{sqlite,postgres}/v0019.sql`.

### `coordinator_runtime` (one row per coordinator this feature started or removed; FR-002)

| column | type | note |
|---|---|---|
| tenant_id | TEXT | PK part |
| coordinator_id | TEXT | PK part; FK `(tenant_id, coordinator_id)` to `coordinators` |
| placement | TEXT NOT NULL | `dedicated` (a pod of its own) or `none` (no dedicated pod: provisioner off or backend `pod`, US1.4) |
| state | TEXT NOT NULL | `starting`, `running`, `recovering`, `failed`, `removing`, `removed`; `none` placement uses `running`/`removed` only for its session |
| cause | TEXT | the last failure cause key (`coordinator.pod.*`), null when none |
| cause_detail | TEXT | plain words for the user (the listener's or provisioner's message); never a secret (#2689 FR-012) |
| instance | TEXT | the provisioned-daemon row id of the current attempt (= daemon id); null when none |
| attempts | INTEGER NOT NULL DEFAULT 0 | failed attempts in the current series (FR-005) |
| series_started_at | BIGINT NOT NULL | unix seconds |
| running_since | BIGINT | when it last became `running`; null otherwise |
| session_id | TEXT | the coordinator session on the current daemon, once started |
| last_briefing | TEXT | the first prompt of the last started session (for the user and the e2e; SC-006) |
| unlinked_since | BIGINT | when the current daemon's link was first seen down; null while linked |
| updated_at | BIGINT NOT NULL | unix seconds |

A write that changes `instance` is a compare-and-set on the old value, so two writers can never install two
instances (FR-013): `WHERE instance IS $old` on SQLite, `WHERE instance IS NOT DISTINCT FROM $old` on PostgreSQL
(where `IS` takes no value), both matching a null old value.

### `coordinator_areas` (where a state area exists; FR-020)

| column | type | note |
|---|---|---|
| tenant_id, coordinator_id | TEXT | PK part; FK to `coordinators` |
| daemon_id | TEXT | PK part; the daemon holding the area |
| state | TEXT NOT NULL | `present` or `remove_pending` (removal sent when the daemon next links) |
| created_at | BIGINT NOT NULL | unix seconds |

A row is written when a `CoordinatorSessionStarted` answer arrives (`present`), deleted when the daemon confirms a
removal, and set `remove_pending` when a removal finds the daemon offline. A dedicated pod's row is deleted with the
pod.

## Orchestrator store, migration `0020_coordinator_area_backups.sql` (milestone 4, D15; SQLite and PostgreSQL)

Fixtures `tests/fixtures/orchestrator/{sqlite,postgres}/v0020.sql`.

### `coordinator_area_backups` (the latest area backup of a dedicated coordinator; FR-023)

| column | type | note |
|---|---|---|
| tenant_id, coordinator_id | TEXT | PK; FK `(tenant_id, coordinator_id)` to `coordinators` |
| head | TEXT NOT NULL | the `state` commit of the stored bundle |
| size | BIGINT NOT NULL | bytes of the stored bundle |
| bundle | BLOB (SQLite) / BYTEA (PostgreSQL) NOT NULL | the bundle; at most 4 MiB (FR-022); never in a client answer |
| received_at | BIGINT NOT NULL | unix seconds, when the stored bundle arrived |
| cause | TEXT | `coordinator.backup.over_cap` (a later notice was over the cap; a stored bundle clears it) or `coordinator.backup.restore_failed` (FR-024; only a later successful restore clears it); null when none |
| updated_at | BIGINT NOT NULL | unix seconds |

Written only from a bundle whose sender is the daemon of `coordinator_runtime.instance` (placement `dedicated`).
No row is created by an over-cap notice alone (nothing to keep). Deleted with the coordinator's area rows on removal.

### `units` (#2450, unchanged schema)

`NewUnit` gains an optional coordinator (`NewUnit::for_coordinator`); `start_unit` uses it, else the implicit one
(R8). On a loss, every `running` unit of the coordinator on the lost daemon is set `stopped`, its daemon kept
(FR-012).

## Core types (render-free, `micold-core`)

### `orchestrator/coordinator_pod.rs` (NEW)

- `PodState { Starting, Running, Recovering, Failed, Removing, Removed }` and `Placement { Dedicated, None }`.
- `PodRecord` (the row above as a type; `instance: Option<String>` is placement-only and has no `Serialize`, like
  `StoredUnit`, so it cannot reach an agent-facing form; SC-006).
- `PodCause` (keys below) and `Observation { instance: InstanceSeen, linked: bool, session: SessionSeen, now }`.
- `fn step(record, observation, bounds) -> (PodRecord, Vec<Effect>)`: the pure transition. `Effect` =
  `CreateInstance`, `RemoveInstance(id)`, `RetireDaemon(id)`, `StartSession { briefing: BriefingKind,
  require_existing_area }`, `StopUnitsOn(daemon)`, `Fail(PodCause)`.
- `Bounds { max_attempts: 3, stable: 600 s, relink: 180 s }`.

Series rule (FR-005): a series begins at creation, at `start_coordinator` of a `failed` coordinator, and at a loss or
session end of a coordinator `running` for at least `stable`; a failed attempt is an enrol timeout, a refused or
failed instance, or a loss or session end within `stable` of `running_since`; the third failed attempt of a series
is `Failed`. `ListenerNotRunning` never counts, nor does a start interrupted by an orchestrator restart: its instance
is taken over (plan *Design* 6, FR-014).

### `orchestrator/briefing.rs` (NEW)

`Briefing::first(name, projects)`, `::after_loss(name, projects, units)`, `::after_session_end(name, projects,
units)`; `render() -> String`. Inputs are `UnitRecord`s (no daemon field), so no briefing can name a daemon (FR-011,
SC-006). An empty project list renders the "no projects" sentence (FR-021).

### State transitions

```text
create (dedicated) ─▶ starting ──online + session started──▶ running
starting ──failed attempt (<3)──▶ starting (new row)        starting ──3rd failed──▶ failed
running ──loss / session end──▶ recovering ──▶ (as starting)  failed ──start_coordinator──▶ starting (new series)
any (not removed) ──remove_coordinator──▶ removing ──▶ removed
keep retention ──▶ failed (cause retention_keep, no attempt)
```

## Daemon state (may be lost)

### State area (FR-017)

`<data_dir>/coordinator-areas/<coordinator id>/` is a git repository (branch `main`, one initial commit); the area
is its worktree `.claude/worktrees/state` on branch `state`. Layout written by the runtime at creation:

| path | written by |
|---|---|
| `memory.md`, `decisions.md`, `notes/.keep` | runtime (empty), then the session |
| `coordinator.toml` | runtime: `id`, `name` (no projects, no daemon) |
| `ledger.md` | runtime only, from `CoordinatorLedgerWrite` |

`.claude/` is excluded through `.git/info/exclude`. Each settled change (2 s debounce) is one commit (FR-019).

M4: each commit marks the area dirty; a bundle of `--branches` is sent 5 s after the last commit or 30 s after the
first unsent one (FR-022), and once per area after each link confirmation. M5: a restore (FR-024) makes this layout from
the bundle's branches instead of writing it.

### Catalog project tag

`micold_core::project::Project` gains `area: Option<CoordinatorAreaTag { coordinator: String, name: String }>`
(`#[serde(default)]`, persisted in the catalog file). Tagged projects are left out of `project_identities`, of the
registry sync and of user project add/remove/rename.

## Cause keys (i18n, dotted)

`coordinator.pod.failed`, `coordinator.pod.not_enrolled`, `coordinator.pod.listener_not_running`,
`coordinator.pod.retention_keep`, `coordinator.pod.quota_exceeded`, `coordinator.pod.unschedulable`,
`coordinator.pod.no_template`, `coordinator.pod.lost`, `coordinator.pod.session_ended`,
`coordinator.pod.rollout` (#2820: a `running` coordinator whose pod a template change replaces),
`coordinator.pod.owned` (the refusal of FR-015), `coordinator.state.<state>` for each state. On the backup only
(`CoordinatorRuntimeView.backup.cause`, API values with no new web text in this cut): `coordinator.backup.over_cap`
(M4), `coordinator.backup.restore_failed` (M5).
