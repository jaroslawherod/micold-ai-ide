# Client API: 3247

All types are Rust definitions in `crates/micold-core/src/platform/client_api/`; the client's are generated. All changes are additive.

## Requests

| Request | Role | Milestone |
|---|---|---|
| `set_coordinator_setting { coordinator, setting, value?, confirm? }` | operator; `approval`: owner | 1 |
| `set_task_setting { task, setting, value?, confirm? }` | operator; `approval`: owner | 1 |
| `preview_approval { change }` with `task { task, value? }`, `coordinator { coordinator, value? }`, `projects { coordinator, projects }`, `project { project, required }` | owner | 1 |
| `set_coordinator_projects { …, confirm? }` | operator; owner when it adds to a `not_required` coordinator | 1 |

- No `value` removes the value. `setting` and `value` are one tagged type per level.
- `confirm { projects: [..], tasks: [..] }` is taken from the preview; `tasks` counts only for a lift.
- `set_coordinator_auto_fix`, `set_task_auto_fix` and `set_coordinator_choices` stay as they are for auto-fix and for the coordinator's model and effort.
- A task that ended is refused as by `set_task_auto_fix`.

| Refusal | When |
|---|---|
| `owner_only` | the approval, or adding a project to a `not_required` coordinator, by another role |
| `confirmation_outdated` | a needed `confirm` is missing or names something else; carries the current preview |
| `invalid_setting` | outside the range or choices; carries them |
| `not_settable` | memory or processor of a task whose worker has no pod of its own |

## Rows

- `CoordinatorRow.settings`: per setting with a coordinator level `{ value?, projects: [{ project, in_force, source }] }`.
- `TaskRow.settings`: per setting with a task level `{ choice, in_force, source, note? }`; not on an ended task. `note`: `holds_for_next_worker`, `holds_for_next_pod`, `cut { to }`, `effort_not_applied`, `not_applied`, `no_own_pod`.
- `TaskRow.settings` also has what `default` stands for: `{ in_force, source }`.
- `ProjectBoard.overridden_by`: per setting the coordinators with a value of their own (FR-020). The rows of a project's worker settings and of an open proposal get the same for model and effort (FR-030).
- A `source` is `{ level, id?, name? }`.
- `ProjectBoard.require_approval` and `rules` stay the project's own values for older clients.
