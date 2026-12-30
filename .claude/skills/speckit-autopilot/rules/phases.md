# Phases: who runs each, on which model, with which gates

Each flow file ([feature](../flows/feature.md), [bugfix](../flows/bugfix.md),
[bug](../flows/bug.md), [chore](../flows/chore.md), [plan](../flows/plan.md)) is a fixed list of phases. Its table has:

- **Executes**: `unit` is a fresh subagent dispatched with its own `model` and effort and a
  self-contained prompt ([../tasks/dispatch.md](../tasks/dispatch.md), [delegate.md](delegate.md));
  `self` is the orchestrating agent on its own model (dispatch, merge, handoff).
- **Model** and **Effort**: every dispatch names its model, whatever the session runs on. Planning
  phases (spec, clarify, plan, the BUG record and spec patch) and first-round artifact reviews take `"opus"` (the flow files and
  [../tasks/review.md](../tasks/review.md) list the `"sonnet"` exceptions); implementation and
  mechanical phases (tasks list, milestones of every **Tier**, bug, chore, close, re-review rounds,
  checks, log triage) take `"sonnet"`, and the effort column tells them apart. **Haiku is never a
  session or unit model** ([../flows/cost.md](../flows/cost.md)); only `Explore` and workers inside a
  unit may use it. The effort row of cost.md still sets the session's; a unit's effort is the table's.

## Overrides

The orchestrator may override a phase or task from the ledger: a planning task that proves hard moves
to a stronger model, a trivial one moves down, and effort moves either way. An implementation unit
never moves to Opus unless the user asks. It writes the change and why in the ledger's `decisions`
(`phase: dispatch`) and in the task's `tasks` row (`model`, `effort`). A unit never overrides itself.

## Per task

For each task in tasks.md (feature, bugfix; the bug and chore ledgers carry one row) the ledger's
`tasks` list records, in this order, **before the task starts** and while it runs:

- the assignee (`M<K>` unit and session), `model` and `effort`, `executes`, and the `state`
  (`queued`, `running`, `done`);
- the PR, once there is one;
- the **gate list**: *Gates run* (`<gate>: <result>`) and *Gates excluded* (`<gate>: <reason>`),
  chosen from [../tasks/gate.md](../tasks/gate.md) and CI's plan. A gate left out without a reason
  is a review finding ([../rubrics/conformance.md](../rubrics/conformance.md)).

`scripts/autopilot/handoff-check.sh` fails the handoff while a task is not `done` or has no gate
entry with a result or a reason.
