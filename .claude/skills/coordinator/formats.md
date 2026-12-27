# Formats of the bot's ledger and status

Generated from the schemas shared with the `speckit-autopilot` skill
(`.claude/skills/speckit-autopilot/schemas/`); see `scripts/autopilot/schema.sh`. Messages are in
`.claude/skills/speckit-autopilot/schemas/messages.md`.

<!-- schema:begin bot-ledger -->
**bot-ledger** (`schema:bot-ledger`): The bot's ledger `.orchestrator/<bot>.yml`, never committed. `bot-status.sh` renders the status from it and the live state.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `bot` | string | yes |  |
| `projects` | list | yes |  |
| `cap` | int | yes |  |
| `priority` | text | yes |  |
| `focus` | text | no | the owner's current focus |
| `owner` | string | no | session id of the bot acting on this ledger; written by bot-ledger.sh owner |
| `last_tick` | string | yes | events after it are this tick's |
| `units` | list of bot-row | no |  |
| `events` | list | no |  |
| `events[].at` | string | yes |  |
| `events[].event` | enum:event | yes | started, merged, done, answered, restart, reset, deleted, left, failure |
| `events[].unit` | string | yes |  |
| `events[].pr` | int | no |  |
| `events[].sha` | sha | no |  |
| `events[].text` | string | no |  |
| `events[].cause` | enum:cause | no | parent-lost, delete-unconfirmed, cap-breach, oom, restart, stalled, ci-infra, verdict-refused, bash-blocked, invalid-message, gh-auth, orphan, watcher-dead |
| `events[].tokens` | text | no | done events: the Tokens line of the done message, read by token-report.sh --done |
| `events[].wall` | text | no | done events: the Wall line of the done message |
| `notes` | list | no |  |
| `notes[].date` | date | yes |  |
| `notes[].text` | string | yes |  |
| `removed` | list | no | cleaned units |

```yaml
# schema: bot-ledger
bot: bot-1
projects:
  - default
cap: 3
priority: start order
last_tick: "2026-12-14T10:00:00Z"
```
<!-- schema:end bot-ledger -->

<!-- schema:begin bot-row -->
**bot-row** (`schema:bot-row`): One unit in the bot's ledger, written before each effect. Queue order and state say where the unit is.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `unit` | string | yes |  |
| `project` | string | yes |  |
| `issue` | int | yes |  |
| `goal` | string | yes |  |
| `depth` | int | yes |  |
| `worktree` | string | no |  |
| `session` | string | no | the session id |
| `flow` | enum:flow | yes | bug, bugfix, feature, chore, plan |
| `model` | enum:model | yes | opus, sonnet, haiku, fable |
| `effort` | enum:effort | no | low, medium, high, default |
| `state` | enum:state | yes | queued, starting, running, asking, blocked, open, in-review, ci, merged, done, failed, unreachable, escalated, handover |
| `queue` | int | yes | start order of a queued unit, 0 when not queued |
| `started_at` | string | no | when the unit started; bot-status.sh shows the elapsed time in its activity cell |
| `pr` | int | no |  |
| `blocked_by` | list | no | issues that must be closed before a queued unit starts |
| `question` | text | no | the open question of an asking unit |
| `recommended` | string | no | the recommended option of that question |
| `news` | string | no | one line for the status |
| `done_received` | bool | yes | the unit's done message arrived |
| `worktree_deleted` | bool | yes |  |
| `left_reason` | enum:left_reason | no | not-owned, no-done, dirty, needs-confirmation, delete-unconfirmed, pr-open |
| `resets` | list | yes | dates of context resets |

```yaml
# schema: bot-row
unit: u2484
project: default
issue: 2484
goal: the task in one line
depth: 1
flow: chore
model: sonnet
state: running
queue: 0
done_received: false
worktree_deleted: false
resets: []
```
<!-- schema:end bot-row -->

A proposal of a worker setting (#2996) is no question of a unit: its row stays `running`, and `news` says
`proposal <setting> <value> open` until the event `worker_proposal_answered`.

<!-- schema:begin queue -->
**queue** (`schema:queue`): The bot's queue as the status shows it: waiting units in start order and what blocks each start.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `bot` | string | yes |  |
| `queued` | int | yes |  |
| `gate` | enum:gate_result | yes | PASS, FAIL, n/a |
| `order` | list | yes |  |
| `order[].order` | int | yes |  |
| `order[].unit` | string | yes |  |
| `order[].issue` | int | yes |  |
| `order[].blocked_by` | text | yes |  |

```yaml
# schema: queue
bot: bot-1
queued: 1
gate: PASS
order:
  - order: 1
    unit: u2490
    issue: 2490
    blocked_by: none
```
<!-- schema:end queue -->

<!-- schema:begin heartbeat -->
**heartbeat** (`schema:heartbeat`): The status the bot prints at every tick and on a status question; `bot-status.sh` renders it, fixed sections in fixed order, `none` when a section is empty.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `header` | map | yes |  |
| `header.bot` | string | yes |  |
| `header.time` | string | yes |  |
| `header.cap` | int | yes |  |
| `header.live` | int | yes |  |
| `header.gate` | enum:gate_result | yes | PASS, FAIL, n/a |
| `header.memory_gib` | string | yes |  |
| `header.uptime` | string | yes |  |
| `units` | list | yes |  |
| `units[].unit` | string | yes |  |
| `units[].issue` | int | yes |  |
| `units[].flow` | enum:flow | yes | bug, bugfix, feature, chore, plan |
| `units[].model` | enum:model | yes | opus, sonnet, haiku, fable |
| `units[].state` | enum:state | yes | queued, starting, running, asking, blocked, open, in-review, ci, merged, done, failed, unreachable, escalated, handover |
| `units[].activity` | string | yes |  |
| `units[].pr` | int | no |  |
| `units[].checks` | string | yes |  |
| `units[].news` | string | yes |  |
| `queue` | list | yes |  |
| `queue[].order` | int | yes |  |
| `queue[].unit` | string | yes |  |
| `queue[].issue` | int | yes |  |
| `queue[].blocked_by` | text | yes |  |
| `events` | list | yes |  |
| `events[].event` | enum:event | yes | started, merged, done, answered, restart, reset, deleted, left, failure |
| `events[].unit` | string | yes |  |
| `events[].pr` | int | no |  |
| `events[].sha` | sha | no |  |
| `events[].text` | string | no |  |
| `events[].cause` | enum:cause | no | parent-lost, delete-unconfirmed, cap-breach, oom, restart, stalled, ci-infra, verdict-refused, bash-blocked, invalid-message, gh-auth, orphan, watcher-dead |
| `cleanup` | map | yes |  |
| `cleanup.deleted` | list | yes |  |
| `cleanup.pending` | list | no | units whose delete_worktree awaits the owner (left_reason delete-unconfirmed) |
| `cleanup.left` | list | yes |  |
| `cleanup.left[].unit` | string | yes |  |
| `cleanup.left[].reason` | enum:left_reason | yes | not-owned, no-done, dirty, needs-confirmation, delete-unconfirmed, pr-open |
| `needs_user` | list | yes |  |
| `needs_user[].unit` | string | yes |  |
| `needs_user[].question` | string | yes |  |
| `needs_user[].recommended` | string | yes |  |

```yaml
# schema: heartbeat
header:
  bot: bot-1
  time: "2026-12-14T10:30:00Z"
  cap: 3
  live: 1
  gate: PASS
  memory_gib: 1.8
  uptime: 3d 4h
units:
  - unit: u2484
    issue: 2484
    flow: chore
    model: sonnet
    state: running
    activity: working
    checks: "pass 3, pending 1, failed none"
    news: PR open
queue:
  - order: 1
    unit: u2490
    issue: 2490
    blocked_by: none
events:
  - event: started
    unit: u2484
cleanup:
  deleted: []
  left:
    - unit: u2480
      reason: no-done
needs_user:
  - unit: u2484
    question: the open question
    recommended: the recommended option
```
<!-- schema:end heartbeat -->

