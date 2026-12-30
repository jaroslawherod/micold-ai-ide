# Contract: what agents and clients see

No tool and no argument is added. Three refusals are new (`platform/mcp/errors.rs`):

| Code | From | Text |
|---|---|---|
| `steps_missing` | `report_pr`, `watch_pr` with a task | below; in `report_done` an entry of `prs`, no refusal of the call |
| `pr_commit_unread` | the same, and a `report_done` that `succeeded` for the whole call | the pull request's commit could not be read from GitHub, and why; nothing was reported, report again |
| `steps_unread` | the same as `pr_commit_unread` | the worker's host did not say which steps ran, or is not connected; nothing was reported, report again (a coordinator: once the worker is connected) |

`steps_missing`, one line for each step:

```text
pull request shop#5 was not accepted: steps of the task's flow have not passed for its commit 1a2b3c4d5e6f.
- check, step check/1 (test): passed for another commit, 9f8e7d6c5b4a
- review, step review/1 (review): never ran
The task stays in IMPLEMENT. Run them with the flow program (`next`), push the commit they passed for, and report again.
A step that cannot pass: ask your coordinator with ask_coordinator, then try it again. When the step itself is wrong, it is corrected
in the project's flow files, or its action is skipped there with a reason; this task keeps the flow it started with, so its unit is
closed and the work is queued again. Nobody can waive a step.
```

The coordinator's text says the same with its own part in the last lines: answer the worker, or `close_unit` and queue the work again. For a task past
Implement the third line says that the task stays where it is. For a pull request whose refusal does not stand it says why: *shop#7 is not of
this task's branch `one`, so it holds up nothing. If the number is wrong, report the right one*, or *shop#7 is merged* (*is closed*, *is older than
shop#9, which is accepted*)*, so it holds up nothing*. `known` in words: *never ran*, *is under way*, *failed: …*, *stopped: …*, *passed for
another commit, …*, *did not apply for another commit, …*, *passed with uncommitted files*, *did not apply with uncommitted files*.

| Surface | Change |
|---|---|
| `report_pr` of another pull request, accepted while a refusal stands | `next` names the refused pull request and its missing steps, and says that the task goes to CI once that one is accepted or closed |
| `report_done` | `pr_link` of each pull request: `linked` and `not_linked` as today (also for one that another coordinator watches), or `refused` with `missing` (the lines above). For an entry whose refusal stands, `next` says that the report is stored and the task goes on once it is accepted with `report_pr` or closed; every other refused entry carries its "holds up nothing" reason instead. When none was accepted the stored success counts once no refusal stands and each named one is merged or closed: then the task ends. One of another branch than the task's, which nobody watches, is not waited for: when it is named alone the success counts 18 s after it, unless another report was accepted by then. A commit or steps that cannot be read refuse a `succeeded` as a whole before anything is stored. A `failed` is stored in any case: such an entry is `not_linked`, with a `next` that says so |
| `unreported_pr` | `next` names the missing steps when the report of this pull request was refused; the request id is unchanged |
| `worker_idle` | the body says which pull request was refused and names the missing steps; the request id is unchanged |
| `list_queue` | the item has `refused_reports`, as in the client |
| `get_pr`, `list_prs` | a refused one of the task reads as an only monitored one of #2900 |

## Client API

`TaskRow` (generated types):

```json
{
  "steps": { "known": true, "version": "1798329600000.41", "standing": { "action": "review", "step": "review/1", "name": "review", "stopped": false },
             "passed": 5, "total": 11 },
  "refused_reports": [ { "repository": "shop", "number": 5, "commit": "1a2b…", "missing": [ { "action": "review", "id": "review/1", "name": "review",
                         "known": { "kind": "never_ran" } } ] } ]
}
```

- `steps` is absent for a task that never started, and `{ "known": false }` when its steps are not known. `total` counts the steps that are
  neither left out nor skipped. A stop has its reason in `standing`.
- `refused_reports` is absent when none stands.

| Request | Answer | Who |
|---|---|---|
| `get_task_steps { task }` | `task_steps { version, steps: StepsView }`; an error when they are not known | every role that sees the board |
| `get_project_flow { project }` | `project_flow { flow: ProjectFlow }`, within 10 s | every role that sees the settings |

`StepsView` and `ProjectFlow`: [data-model.md](../data-model.md); `found` is not in the answer.
