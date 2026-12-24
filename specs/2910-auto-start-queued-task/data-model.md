# Data model: auto-start (#2910)

- `Limits.auto_start: bool` (default false), `Limits.max_waiting_in_plan: u32` (default 1, 1..=100).
- `KanbanRulesOverride.auto_start: Option<bool>`, `.max_waiting_in_plan: Option<i64>`; absent means the default or the install value.
- `BoardRules` (client API) gains the same two resolved fields.
- `Candidate { task, fast_path, created_at, held }` in, `AutoStart { coordinator, task: TaskSummary }` out: the selector's types (not stored).
- Event `auto_started` (messages store, not a new table): body `{ "task": id, "title": ..., "project": ..., "target": phase }`; key `auto_started:<task>:a<attempt>`, so one notice per start.
- Hold: queued task row gains `auto_start_held` (bool, default false); set by auto-start on a real start failure, cleared by `start_task` and `reorder_task`.
- Event `auto_start_failed`: body `{ task, project, cause }`; key `auto_start_failed:<task>:a<attempt>`; stored once on a real start failure.
