# Formats of the run's artifacts

One YAML template per artifact in [../schemas/](./). The blocks below are generated from
them (`scripts/autopilot/schema.sh drift --fix`); create a document with `schema.sh new <kind>`,
check it with `schema.sh validate <kind> <file|->` before a message or a PR. Shared field names
(`unit`, `issue`, `pr`, `sha`, `flow`, `effort`, `model`, `state`) have one meaning and one enum in
every schema ([../schemas/enums.yml](enums.yml)). The `effort` labels on an issue know
only `high` and `low`: `default` and `medium` set no `effort:*` label.

<!-- schema:begin ledger -->
**ledger** (`schema:ledger`): The run ledger, `specs/**/*.autopilot.yml`. Review rows are written only by record-verdict.sh.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `flow` | enum:flow | yes | bug, bugfix, feature, chore, plan |
| `issue` | int | yes |  |
| `slug` | string | yes |  |
| `input` | text | yes |  |
| `labels` | list | yes | those read at entry |
| `effort` | enum:effort | yes | low, medium, high, default |
| `model` | enum:model | yes | opus, sonnet, haiku, fable |
| `supervised` | bool | yes | the run started with AUTOPILOT_SUPERVISED |
| `worktree_branch` | string | yes | exactly git branch --show-current |
| `started` | date | yes |  |
| `phase` | enum:phase | yes | spec, clarify, plan, tasks, milestones, close, bug, bugfix, chore, done |
| `next_step` | text | yes |  |
| `prs` | list | yes |  |
| `prs[].pr` | int | yes |  |
| `prs[].purpose` | string | yes |  |
| `prs[].state` | enum:state | yes | queued, starting, running, asking, blocked, open, in-review, ci, merged, done, failed, unreachable, escalated, handover |
| `prs[].sha` | sha | no | the merge SHA |
| `milestones` | list | yes |  |
| `milestones[].id` | string | yes |  |
| `milestones[].tasks` | string | yes |  |
| `milestones[].tier` | string | yes |  |
| `milestones[].deliverable` | string | yes |  |
| `milestones[].pr` | int | no |  |
| `milestones[].state` | enum:state | yes | queued, starting, running, asking, blocked, open, in-review, ci, merged, done, failed, unreachable, escalated, handover |
| `tasks` | list | yes |  |
| `tasks[].id` | string | yes |  |
| `tasks[].unit` | string | yes |  |
| `tasks[].session` | string | no | the session id |
| `tasks[].model` | enum:model | yes | opus, sonnet, haiku, fable |
| `tasks[].effort` | enum:effort | yes | low, medium, high, default |
| `tasks[].executes` | enum:executes | yes | self, unit |
| `tasks[].state` | enum:state | yes | queued, starting, running, asking, blocked, open, in-review, ci, merged, done, failed, unreachable, escalated, handover |
| `tasks[].pr` | int | no |  |
| `tasks[].gates` | list of gates-item | yes | gate list, see gates |
| `decisions` | list | yes |  |
| `decisions[].id` | string | yes |  |
| `decisions[].phase` | enum:phase | yes | spec, clarify, plan, tasks, milestones, close, bug, bugfix, chore, done |
| `decisions[].question` | string | yes |  |
| `decisions[].answer` | string | yes |  |
| `decisions[].by` | enum:decided_by | yes | agent-resolved, user, supervisor |
| `decisions[].evidence` | string | yes |  |
| `reviews` | list | yes | appended by record-verdict.sh, never edited by hand |
| `reviews[].review` | string | yes |  |
| `reviews[].round` | int | yes |  |
| `reviews[].scope` | string | yes |  |
| `reviews[].head` | sha | yes |  |
| `reviews[].snapshot` | string | yes |  |
| `reviews[].verdict` | string | yes |  |
| `declined` | list | yes |  |
| `declined[].milestone` | string | yes |  |
| `declined[].review` | string | yes |  |
| `declined[].finding` | string | yes |  |
| `declined[].why` | string | yes |  |
| `tokens` | list | no | token rows, read by token-report.sh; sum only the `unit` rows |
| `tokens[].phase` | string | yes |  |
| `tokens[].kind` | string | yes | unit, total or model |
| `tokens[].unit` | string | yes |  |
| `tokens[].model_name` | string | yes |  |
| `tokens[].effort_level` | string | yes |  |
| `tokens[].executes` | string | yes |  |
| `tokens[].input` | int | yes |  |
| `tokens[].cache_read` | int | yes |  |
| `tokens[].cache_write` | int | yes |  |
| `tokens[].output` | int | yes |  |
| `tokens[].cost_eq` | int | yes |  |
| `tokens[].wall_s` | int | yes |  |
| `tokens[].tool_calls` | int | yes |  |
| `tokens[].rebuilds` | int | yes |  |
| `tokens[].review_rounds` | string | no |  |
| `phase_times` | list | no | wall time per phase or task; checkpoint.sh and handoff-check.sh --close append the work row of each finished phase with its tokens rows, its seconds less the waits that have a row of their own; read by time-report.sh. A PR's CI wait is one row of kind ci (merge watcher start to merge) with queued_seconds, the time its first check sat queued |
| `phase_times[].phase` | string | yes |  |
| `phase_times[].kind` | string | yes | work, ci, review, queue, blocked or owner |
| `phase_times[].started_at` | string | yes |  |
| `phase_times[].ended_at` | string | yes |  |
| `phase_times[].wall_seconds` | int | yes |  |
| `phase_times[].queued_seconds` | int | no | ci rows: seconds the first check sat queued |
| `handover` | text | yes | what is done and next, or None. |
| `escalation` | text | yes | the open question, or None. |
| `followups` | list | yes |  |

```yaml
# schema: ledger
flow: chore
issue: 2484
slug: schemas
input: "The user's prompt, verbatim"
labels:
  - "flow:chore"
effort: default
model: sonnet
supervised: true
worktree_branch: chore/2484_schemas
started: 2026-12-14
phase: chore
next_step: The one action a resumed session takes first
prs:
  - pr: 2550
    purpose: Chore
    state: open
milestones:
  - id: M1
    tasks: T001-T018
    tier: full
    deliverable: what ships
    state: queued
tasks:
  - id: C
    unit: C unit
    model: sonnet
    effort: medium
    executes: unit
    state: running
    gates:
      - gate: scoped-gate
        status: run
        result: green at 483fefbad
decisions:
  - id: D1
    phase: plan
    question: the question
    answer: the answer
    by: agent-resolved
    evidence: "path#section"
reviews:
  - review: Review B M1
    round: 1
    scope: M1
    head: 0123456789abcdef0123456789abcdef01234567
    snapshot: "tree:head"
    verdict: "CHANGES: 2 MAJOR"
declined:
  - milestone: M1
    review: A
    finding: the finding
    why: why declined
handover: None.
escalation: None.
followups: []
```
<!-- schema:end ledger -->

<!-- schema:begin gates-item -->
**gates-item** (`schema:gates-item`): One gate of a task's gate list (the item of gates.gates and ledger.tasks.gates).

| Field | Type | Required | Values or note |
|---|---|---|---|
| `gate` | string | yes |  |
| `status` | enum:gate_status | yes | run, excluded |
| `result` | text | when status is run |  |
| `reason` | text | when status is excluded |  |

```yaml
# schema: gates-item
gate: scoped-gate
status: run
result: green at 483fefbad
```
<!-- schema:end gates-item -->

<!-- schema:begin gates -->
**gates** (`schema:gates`): The gate list of one task. A gate run has a result; a gate left out has a reason.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `task` | string | yes |  |
| `gates` | list of gates-item | yes |  |

```yaml
# schema: gates
task: C
gates:
  - gate: scoped-gate
    status: run
    result: green at 483fefbad
```
<!-- schema:end gates -->

<!-- schema:begin issue -->
**issue** (`schema:issue`): The body of an issue a parent session or an orchestrator files. `schema.sh render issue <file>` writes the Markdown; labels carry flow and effort.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `title` | string | yes |  |
| `goal` | text | yes |  |
| `scope` | list | yes |  |
| `acceptance` | list | yes |  |
| `depends` | list | yes | issue numbers that must merge first |
| `flow` | enum:flow | yes | bug, bugfix, feature, chore, plan |
| `effort` | enum:effort | yes | low, medium, high, default |
| `labels` | list | yes | flow:<flow> and effort:<effort> are required |

```yaml
# schema: issue
title: "ci(autopilot): a task in one line"
goal: "What and why, in the user's words."
scope:
  - The first thing to do
acceptance:
  - An observable result
depends: []
flow: chore
effort: default
labels:
  - "flow:chore"
  - "effort:default"
```
<!-- schema:end issue -->

<!-- schema:begin pr -->
**pr** (`schema:pr`): A PR's body. `schema.sh render pr <file>` writes the Markdown and ends it with `Refs

| Field | Type | Required | Values or note |
|---|---|---|---|
| `title` | string | yes | ends with (#<issue>) |
| `issue` | int | yes |  |
| `flow` | enum:flow | yes | bug, bugfix, feature, chore, plan |
| `why` | text | yes |  |
| `proof` | text | yes |  |
| `classify` | string | yes | the CI classify line |
| `local_checks` | list | yes |  |
| `followups` | list | yes |  |

```yaml
# schema: pr
title: "ci(autopilot): schemas (#2484)"
issue: 2484
flow: chore
why: Why the change.
proof: "How it was proven: the failing test, or the completeness check."
classify: "Flow: chore (docs-only), CI classify docs_only=true"
local_checks:
  - scripts/tests/autopilot-schema.test.sh green at 483fefbad
followups: []
```
<!-- schema:end pr -->

<!-- schema:begin handoff -->
**handoff** (`schema:handoff`): The WORK COMPLETE report the orchestrator sends and a unit's DONE is checked against.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `issue` | int | yes |  |
| `flow` | enum:flow | yes | bug, bugfix, feature, chore, plan |
| `summary` | string | yes |  |
| `delivered` | list | yes |  |
| `delivered[].pr` | int | yes |  |
| `delivered[].sha` | sha | yes |  |
| `delivered[].what` | string | yes |  |
| `decisions_user` | int | yes |  |
| `decisions_agent` | int | yes |  |
| `ledger` | string | yes |  |
| `followups` | list | yes |  |
| `tasks_done` | bool | yes |  |
| `gates_ok` | bool | yes | every gate run or excluded with a reason |

```yaml
# schema: handoff
issue: 2484
flow: chore
summary: the task in one line
delivered:
  - pr: 2550
    sha: 483fefbad
    what: what changed
decisions_user: 0
decisions_agent: 0
ledger: specs/quick/2026-12-14-2484-schemas.autopilot.yml
followups: []
tasks_done: true
gates_ok: true
```
<!-- schema:end handoff -->

## The unit's durable state (#2720)

A unit's worktree keeps `.autopilot/unit-state.json`, a `unit-state` record, never under `/tmp`:
`checkpoint.sh` writes it (`scripts/autopilot/unit-state.sh write`), so it survives a killed writer
and a deleted `$TMPDIR`. `.autopilot/beat` holds the epoch seconds of the last tool call (the
PostToolUse hook `context-hook.py`) or of the last turn of a background wait loop
(`unit-state.sh beat`); neither writes anything while no record exists. `wait-merge.sh` keeps
`.autopilot/watcher-<pr>.json` (`pr`, `pid`, `beat`) while it polls. `unit-state.sh show` prints all
three. `schema.sh validate unit-state <file>` reads the JSON record.

<!-- schema:begin unit-state -->
**unit-state** (`schema:unit-state`): A unit's durable state record, .autopilot/unit-state.json in its worktree (never /tmp). checkpoint.sh and unit-state.sh write it; a parent session reads it by worktree path.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `branch` | string | yes | git branch --show-current |
| `head` | sha | yes | git rev-parse HEAD when written |
| `task` | string | yes | the ledger's first task row not yet merged or done, else its phase |
| `pr` | int | no | the ledger's latest open PR, null when none |
| `ledger` | string | yes | path relative to the worktree |
| `written` | string | yes | UTC time of the write |
| `gh_auth` | enum:gh_auth | yes | ok, failed, unknown |

```yaml
# schema: unit-state
branch: chore/2720_m1-durable-unit-state
head: 483fefbad
task: C
ledger: specs/quick/2026-12-19-2720-state.autopilot.yml
written: "2026-12-19T10:30:00Z"
gh_auth: ok
```
<!-- schema:end unit-state -->

## The plan flow's formats (#2485)

The plan of an epic is the `plan` template: `schema.sh new plan` writes one, `validate plan <file>`
checks it, `render plan <file>` writes the marked section (`<!-- plan:start -->` to
`<!-- plan:end -->`) of the epic body. `scripts/autopilot/plan-tasks.sh` reads its `milestones`. The plan unit's last message is `plan-done`
([messages](messages.md)).

<!-- schema:begin plan -->
**plan** (`schema:plan`): The plan of an epic (#2485), the structure behind the marked plan section of the epic body or specs/<epic>-<slug>/plan.md. plan-tasks.sh reads its milestones to create the tracker tasks.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `epic` | int | yes | the epic's issue number |
| `mode` | enum:plan_mode | yes | issue, file |
| `tracker` | enum:tracker | yes | github, jira |
| `jira_project` | string | no | only when the epic names one; never guessed |
| `goal` | text | yes |  |
| `scope` | list | yes |  |
| `out_of_scope` | list | yes |  |
| `dependency_order` | text | yes |  |
| `risks` | list | yes |  |
| `decisions` | list | yes | decisions taken in the plan, with their evidence |
| `milestones` | list | yes |  |
| `milestones[].id` | string | yes |  |
| `milestones[].title` | string | yes |  |
| `milestones[].goal` | text | yes |  |
| `milestones[].acceptance` | list | yes |  |
| `milestones[].tests` | list | yes |  |
| `milestones[].depends` | list | yes | milestone ids, earlier ones only |
| `milestones[].flow` | enum:flow | yes | bug, bugfix, feature, chore, plan |
| `milestones[].effort` | enum:effort | yes | low, medium, high, default |
| `milestones[].task` | int | no | the tracker task, set by plan-tasks.sh |

```yaml
# schema: plan
epic: 2286
mode: issue
tracker: github
goal: What the epic delivers and why.
scope:
  - What is in
out_of_scope: []
dependency_order: "M1, then M2 and M3 in parallel, then M4"
risks: []
decisions: []
milestones:
  - id: M1
    title: The first deliverable
    goal: What a user or developer can observe on main after it merges.
    acceptance:
      - An observable result
    tests:
      - The suite or command that proves it
    depends: []
    flow: chore
    effort: default
```
<!-- schema:end plan -->
