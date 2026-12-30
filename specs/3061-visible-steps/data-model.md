# Data model: The owner sees each step

SQL is one migration, `0053_task_steps.sql`, for `sqlite` and `postgres`.

## In the worker's journal

New keys of format 1: [contracts/steps.md](contracts/steps.md), *Journal*.

## `StepsReport` (Rust, `micold-core/src/coordination/task_steps.rs`)

What leaves the pod: `began`, `changes`, `column`, `returned`, `planned`, `current { id, since, heads, clean }`, `stopped` (the id alone),
`attempts`, `results`. The daemon reads the journal into this type and sends nothing else. A text over 1,000 characters is cut, with
`cut` set.

## `StepsView`

| Entity | Fields |
|---|---|
| StepsView | `standing` (the step in hand or the one the flow stopped at, with which of the two), `actions[]` |
| ActionView | `action`, `column`, `state`: `runs`, `skipped { reason }`, `left_out { why }`, `nothing_to_do`; `steps[]` |
| StepView | `id`, `name`, `kind`, `part`, `state`, `at`, `attempts`, `code`, `value`, `reason`, `cut`, `commits[] { repository, commit }`, `clean`, `found[]` (not sent to a client) |

### State of a step

The first row that holds.

| State | When |
|---|---|
| `under_way` | it is the step in hand |
| `stopped` | the last result is *stopped*; the flow stands there when it is `stopped` of the report |
| `passed`, `failed`, `did_not_apply` | the last result |
| `left_out` (`fast_path`) | an action of Plan, the task is on the fast path and never went back to Plan |
| `left_out` (`red`, `changes`, `conflict`) | an action that begins with a return, and the task is not back for that reason |
| `left_out` (`passed_by`) | its column lies before the one the flow stands in: the worker went on without it, or its record of it is lost |
| `not_reached` | else |

A skipped action has the state `skipped` itself; its own step is not in the flow, and those before and after it have states of their own
by this table. An action without a step has `nothing_to_do`.

A default step whose replacing step passed for the same commits is `did_not_apply` with the code `replaced`, also before the program has
said so.

## `task_steps` (orchestrator)

| Column | Meaning |
|---|---|
| `tenant_id`, `task_id` | primary key; one row for a task |
| `digest` | of the flow it is about: that of `task_flows`, else the row is not read |
| `began`, `changes` | the order of reports |
| `view` | `StepsView`, JSON |
| `short` | what the board shows, JSON |
| `told_at` | Unix seconds |

Written by `record_steps` alone, when `(began, changes)` is larger. Deleted in the transaction that claims a new start, and with the task.
It stays when the task is over.

No row: the card says that the steps are not known, or nothing when the task has no start time. It never makes a report accepted
(plan.md, design 4).

## `step_reports` (orchestrator)

| Column | Meaning |
|---|---|
| `tenant_id`, `task_id`, `repository`, `number` | primary key |
| `digest` | the start it belongs to |
| `accepted_commit` | the commit of the last accepted report, empty when it was accepted without reading it; null without one |
| `accepted_at` | when the judgement of that report began, Unix milliseconds; null without one |
| `refused_commit`, `missing`, `refused_at` | the standing refusal: the commit, `MissingStep[]` as JSON, when its judgement began, Unix milliseconds; null without one |

| Event | `accepted_commit` | Refusal |
|---|---|---|
| a report is refused, the pull request is the task's (plan.md, design 4), open, and none with a larger number in the repository has an `accepted_commit` | unchanged | set, over an earlier one |
| a report is refused otherwise, or for the commit in `accepted_commit`, or its judgement began before that of what is stored | unchanged | not set |
| a report is accepted (`board::reported`) | the commit, unless a later judged one is stored | cleared, but for one of another commit that was judged later |
| a look finds an `accepted_commit` at a larger number of the repository | unchanged | cleared |
| a look finds the pull request merged or closed by a read later than `refused_at` | unchanged | cleared |
| the task goes to To do or ends | unchanged | cleared |
| a new start, the task is deleted | the row is deleted | |

The state of a refused pull request is read from `pr_monitors` through the links of the unit, those that are only monitored and those that ended
included; `Facts.prs` has only the accepted ones. A monitor that is made again begins with the state it ended with, hence "later than".

A report that the steps allow and that today's rule refuses (`checks_still_failed`, `conflict_not_resolved`) is not accepted: the refusal
stands.

## `MissingStep`

`action`, `id`, `name`, `known`:

| `known` | Fields |
|---|---|
| `never_ran` | |
| `under_way` | |
| `failed`, `stopped` | `code?`, `value?`, `reason`, `cut`, `commit?` |
| `other_commit` | `result` (`passed`, `did_not_apply`), `commit` |
| `uncommitted` | `result` |

## Changed records

- `Facts.refused`: the pull requests with a standing refusal (`board.rs`). Not empty and in Plan or Implement: `observe` judges as
  today, but wants no move to CI and gives no ending `Merged` or `DoneWithoutPr`.
- `PrRead` (`pr_monitor.rs`) gets the name of the head branch.
- `About.refused` (`unit_supervision.rs`), for the texts at a turn's end.
- `TaskRow.steps`, `TaskRow.refused_reports`: [contracts/tools-and-client.md](contracts/tools-and-client.md).

## `ProjectFlow` (client API, not stored)

| Variant | Fields |
|---|---|
| `combined` | `commit`, `repository`, `has_files`, `worker_prompt` (`none`, `addition`, `replacement`), `actions[]`: `action`, `column`, `skipped?`, `steps[]`: `id`, `name`, `kind`, `layer`, `part`, `paths[]`, `labels[]`, `flow?`; `warnings[]` |
| `mistakes` | `commit`, `mistakes[]`, `more`, as in `FlowRefusal` |
| `unreadable` | `reason`, `detail`, as in `FlowRefusal` |
