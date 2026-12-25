# Data model: Default models for coordinators and workers in Settings

## Stored values (FR-001)

Migration `0039_default_models.sql`, the same in `migrations/postgres/` and `migrations/sqlite/`; take
the next free number if another PR lands 0039 first.

```sql
CREATE TABLE default_models (
    tenant_id TEXT NOT NULL,
    role TEXT NOT NULL,   -- 'coordinator' or 'worker'
    model TEXT,           -- null is "Default"
    PRIMARY KEY (tenant_id, role)
);
```

No row, or `NULL`: "Default". Written by `set` alone: insert the row if it is missing, lock it, read the
value before, write the new one, all in one transaction.

| Rust type (`coordination::coordinator`) | Content |
|---|---|
| `DefaultModels { coordinator: ModelChoice, worker: ModelChoice }` | what starts use; a stored text that is no model name reads as `Default` with a warning, as in `SessionPicks::stored` |

`DefaultModelRole { Coordinator, Worker }` and the wire pair are in
[contracts/client-api.md](contracts/client-api.md). A stored name outside `MODEL_SHORTCUTS` is kept,
shown and used; only a *write* is checked against the list.

## Model of a start (FR-004, FR-005)

The first level that names a model wins:

| Session | 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| Coordinator's | its own model | `DefaultModels.coordinator` | CLI's default | |
| Worker's, started | named in the call (`"default"` ends here with the CLI's default) | coordinator's worker model | `DefaultModels.worker` | CLI's default |
| Worker's, replacing a known session | that session's model, or the CLI's default if it has none | | | |
| Worker's, replacing an unknown session | coordinator's worker model | `DefaultModels.worker` | CLI's default | |

`SessionPicks::or_model(self, default: &ModelChoice) -> SessionPicks`: `model` becomes `default` when it
is `Default`; `effort` is returned as it was. A worker started with `structured: false` takes none.

The result is resolved once. It is then the session's own pick (kept by its daemon) and, for a worker
with a pod, also `worker_pods.model`; a later change of a default reaches neither.

The shared vector `packages/protocol/tests/vectors/default-models.json` holds rows
`{ name, session: "coordinator" | "worker", defaults, choices, named?, model }`, where `model: null` is
the CLI's default.

## Audit (FR-011)

Action `default_model.set`, target `coordinator` or `worker`, detail `before=<name|default>
after=<name|default>`; only when the two differ.

## What is shown (FR-013), client

`defaults` is `snapshot.defaultModels`. "Default (M)" is "Default" with the Settings default M; with none
named, or not read yet, plain "Default".

| Place | Condition | Model shown |
|---|---|---|
| Coordinator line | `runtime.state` is `running`, and its session is not listed as `stopped` (the runtime of a coordinator with no pod of its own stays `running` when its session ends) | the session's reported model, else the session's `model`, else plain "Default" (also when the session is not listed yet) |
| | any other state | the coordinator's own model, else "Default (`defaults.coordinator`)" |
| New-workers line | always | the coordinator's worker model, else "Default (`defaults.worker`)" |
| Dialog, coordinator chip and its "Default" item | always | the picked model, else "Default (`defaults.coordinator`)" |
| Dialog, workers chip and its "Default" item | always | the picked model, else "Default (`defaults.worker`)" |
| Worker rows | unchanged from #2811 | |

The effort in the coordinator line follows the same condition (the session's while it runs, else the
stored one) and never names a Settings value.
