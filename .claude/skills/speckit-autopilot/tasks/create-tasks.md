# Task: create the tracker tasks (plan unit, after a clean review)

When: the Review unit returned `CLEAN` (`issue` mode), or the plan PR merged (`file` mode). Never
before: the tasks must match the reviewed or merged plan.

1. **Dry run.** Write the plan to a scratch file as the `plan` template and run
   `scripts/autopilot/plan-tasks.sh <plan.yml>`. It validates the template, refuses a dependency on a
   later milestone or a task that runs the plan flow, and prints each task with its labels and
   blocked-by list, or `exists` when the epic already has it. Read it against the milestone table.
2. **Create.** `scripts/autopilot/plan-tasks.sh <plan.yml> --apply`. Each task is an issue from the
   issue template ([formats](../schemas/formats.md), `issue`) with `flow:*` and `effort:*` labels,
   `Parent: #<epic>`, the dependencies as `depends` and blocked-by links, and a marker
   `<!-- plan-task:<epic>:<id> -->`. It adds the missing items to the epic's task list. A re-run
   creates nothing twice, so an interrupted run is simply run again.
   - Tracker `jira` (the epic names a project, the Jira tools are connected): the script prints what
     to create and exits 3; create the tasks with the Jira tools, parent and blocked-by set, and
     record the keys. Never guess a project.
3. **The epic.** Put each task number in the plan's milestone table (`task` field, re-render the
   section as in [plan-epic.md](plan-epic.md) step 6). Run `scripts/autopilot/issue.sh plan <epic> <n>`:
   status line `plan: done, milestones: 0/<n>`, label `plan:done`, `in-progress` removed, the epic
   open.
4. **Ledger:** each `milestones` row's `tasks` field `task <n>`, `state: done`; the `tasks` row done with
   its gates (`plan-tasks.sh`: dry run and apply results; excluded: Rust build, CI).
5. `scripts/autopilot/handoff-check.sh <ledger> --close` must print `OK`: epic open, a task for every
   milestone.

Hands on: return `DONE` with `PR: none` (or the merged plan PR) and the task numbers in dependency
order. The orchestrator hands off ([handoff.md](handoff.md)).
