# Messages between sessions

Every message a unit, the orchestrator and the orchestrator bot send each other is one YAML
document of the kinds below, defined once in [../schemas/](./) and shared with the
`orchestrator-bot` skill. The blocks are generated (`scripts/autopilot/schema.sh drift --fix`),
never retyped; the drift check in `scripts/tests/autopilot-schema-drift.test.sh` fails when they
or a task file disagree with the schema.

- **Create** from the template: `scripts/autopilot/schema.sh new <kind> [field=value ...]`.
- **Validate before sending:** `scripts/autopilot/schema.sh validate <kind> <file|->`. It prints
  `invalid <field>: <why>` for each fault.
- **Receive:** the bot runs `scripts/autopilot/schema.sh receive <file|->` on every message. A
  fault prints `A <unit>: invalid <field>`: send that back as the `a` kind (field `invalid`) and
  do not guess what the sender meant. `msg` names the kind.
- Until the last run that uses them closes, the bot and the readers also accept the old prefix
  messages (`Q <unit>: …`, `A <unit>: …`, `DONE <unit>: …`, `CLEAR <unit>: …`) as free text.

## Roles

| Role | Owns | Never |
|---|---|---|
| Coordinator (the `orchestrator-bot` skill, bot or supervisor mode) | the queue, the ledger, the cap, every start and restart of a unit, answers to a unit's questions it can prove, cleanup of done worktrees | merges a PR, closes an issue, reads a transcript, `cd`s into a child worktree, acts on a run whose worktree `parent` is not its own, guesses an answer about scope, cost, credentials or security |
| Unit (`/speckit-autopilot #<n> supervised`) | its worktree and branch, its feature directory, the PRs in its ledger, merging them on green and closing its issue | starts the next milestone, starts or stops a sibling, asks the user directly, edits another unit's files, waits idle without a way to be woken |

**One milestone per worktree.** A supervised unit runs one milestone (or one plan, bug or chore),
sends `DONE` to the coordinator and stops. The coordinator starts the next item itself as soon as
the `DONE` arrives and a slot is free (`queue.sh pop`); it never waits to be told.

## Who talks to whom

A session reaches only its parent, siblings and direct children.

| Direction | Kinds | When | Reply, and on silence |
|---|---|---|---|
| unit to coordinator (`send_parent_input`) | `q`, `blocked`, `status`, `clear`, `done`, `plan-done` | see the signals below | the coordinator answers with `a` or `esc`; no reply: the unit writes the question in its ledger and stops, the coordinator's next wake re-sends it |
| coordinator to unit (`send_session_input`, to that session only) | `a`, `orchestrator`, `ask-done`, `reset-resume` | after a `q`, at start, when `DONE` is missing, after `/clear` | none expected; a send that fails with `not_found` marks the unit lost, reported once, never retried in a loop |
| coordinator to user | `esc` as plain text, one `PushNotification` | a question the coordinator may not answer | the user answers; nothing is guessed |

A unit never messages the user. A dead peer: the coordinator restarts a dead unit once
(`/speckit-autopilot resume`, same worktree), then escalates; a unit whose parent is gone stops and
records it in its ledger.

## Signals

| Event | Message | Expected reply | Next action |
|---|---|---|---|
| Milestone merged, issue closed | `done` (`plan-done` for a plan unit) | none | coordinator marks `done_received`, cleans the worktree, runs `queue.sh pop` |
| Milestone merged, work left | `done` with `open_items` | none | issue stays open, the unit is not cleaned as finished; the coordinator queues the rest or escalates |
| Question | `q` | `a` (or `a` with `answer: wait`) | coordinator answers with evidence or sends `esc` to the user |
| Blocked | `blocked` | `a` | coordinator frees the slot, queues the next, resumes the unit when the blocker clears |
| Context over the cap | `clear` (`state_path` set) | none | at `awaiting_input` the coordinator sends `/clear`, then `reset-resume` |
| Unit dead (no session, or idle without a process) | none (found on wake) | none | restart once, then `esc` |
| `DONE` missing but PR merged | `ask-done` | `done` | wait for it; never delete before it |

Hand-written messages are a last resort when `schema.sh` is missing: copy the example of the kind
below, use the unit id `u<issue>` of a real issue (file the issue first), and say in the message
that it is unvalidated. The coordinator validates it on receipt either way.


<!-- schema:begin q -->
**q** (`schema:q`): A question a unit sends up through its parent. Only the bot answers it or escalates it to the user.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:Q | yes | Q |
| `unit` | string | yes | the unit id, u<issue> |
| `issue` | int | yes |  |
| `category` | enum:category | yes | scope, cost, credentials, security, other |
| `question` | string | yes | one line |
| `options` | list | yes |  |
| `recommended` | string | yes | one of the options |
| `reason` | text | yes |  |
| `blocks` | text | no | what waits |

```yaml
# schema: q
msg: Q
unit: u2484
issue: 2484
category: scope
question: "Which of the two readers should own the ledger format?"
options:
  - "Reuse ledger-of.sh (Recommended)"
  - A new reader
recommended: Reuse ledger-of.sh
reason: It already finds the ledger by its branch.
```
<!-- schema:end q -->

<!-- schema:begin a -->
**a** (`schema:a`): The answer, sent only to the session that asked. A message that fails validation gets `invalid` instead of a guess.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:A | yes | A |
| `unit` | string | yes |  |
| `re` | const:Q | yes | Q |
| `answer` | string | yes | the chosen option or the text |
| `by` | enum:by | yes | owner, bot |
| `evidence` | text | no | a path or command, when by is bot |
| `invalid` | string | no | the field of the question that failed validation |

```yaml
# schema: a
msg: A
unit: u2484
re: Q
answer: Reuse ledger-of.sh
by: bot
```
<!-- schema:end a -->

<!-- schema:begin done -->
**done** (`schema:done`): The unit's last message to its parent, sent after its PRs merged and its issue closed. handoff-check.sh reads prs and their shas.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:DONE | yes | DONE |
| `unit` | string | yes |  |
| `issue` | int | yes |  |
| `result` | enum:result | yes | merged, closed, dropped |
| `prs` | list | yes |  |
| `prs[].pr` | int | yes |  |
| `prs[].sha` | sha | yes | the merge commit on main |
| `criteria` | text | yes | met, or: not met: <list> |
| `followups` | list | yes | issue numbers or text; empty means none |
| `cleanup` | text | yes |  |
| `tokens` | text | no | the Tokens line of the run |
| `wall` | text | no | the Wall line of the run: total seconds and seconds per kind, from time-report.sh --done-line |
| `open_items` | list | no | work left: the issue stays open and the bot never cleans it as finished; omit or empty when none |

```yaml
# schema: done
msg: DONE
unit: u2484
issue: 2484
result: merged
prs:
  - pr: 2550
    sha: 483fefbad
criteria: met
followups: []
cleanup: "worktree left, the bot deletes it"
```
<!-- schema:end done -->

**When a supervised unit sends `done` (#2607).** Each milestone is covered by exactly one GitHub
issue. A unit sends `done` once its issue's last milestone merged and the issue is closed. It
continues to a next milestone only if that milestone is covered by the same issue; a milestone of
another issue is never continued in the same unit: the bot starts it in a new worktree after the
`done`.

<!-- schema:begin clear -->
**clear** (`schema:clear`): A unit asks its parent for a context reset after recording its state in its ledger.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:CLEAR | yes | CLEAR |
| `unit` | string | yes |  |
| `reason` | string | yes |  |
| `state_path` | string | yes | where the state is recorded |

```yaml
# schema: clear
msg: CLEAR
unit: u2484
reason: context over the cap
state_path: specs/quick/2026-12-14-2484-schemas.autopilot.yml
```
<!-- schema:end clear -->

<!-- schema:begin status -->
**status** (`schema:status`): A progress message from a unit to its parent. It asks for nothing; a question is a `q`, a stop is a `blocked`.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:STATUS | yes | STATUS |
| `unit` | string | yes |  |
| `issue` | int | yes |  |
| `state` | enum:state | yes | queued, starting, running, asking, blocked, open, in-review, ci, merged, done, failed, unreachable, escalated, handover |
| `summary` | string | yes | one line |
| `pr` | int | no |  |
| `next` | text | no | the next action |

```yaml
# schema: status
msg: STATUS
unit: u2484
issue: 2484
state: running
summary: "Schemas merged, writers next"
```
<!-- schema:end status -->

<!-- schema:begin blocked -->
**blocked** (`schema:blocked`): A unit cannot go on and no answer from the bot or owner would change that (a red CI it cannot fix, a missing tool). The bot decides whether to restart or escalate.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:BLOCKED | yes | BLOCKED |
| `unit` | string | yes |  |
| `issue` | int | yes |  |
| `blocker` | text | yes |  |
| `tried` | text | yes |  |
| `needs` | text | yes |  |
| `pr` | int | no |  |

```yaml
# schema: blocked
msg: BLOCKED
unit: u2484
issue: 2484
blocker: CI is red on a test this PR does not touch
tried: "Read the log, reproduced locally"
needs: A decision on whether to merge past the red job
```
<!-- schema:end blocked -->

<!-- schema:begin esc -->
**esc** (`schema:esc`): The bot's escalation to the owner, written in the bot's own session. Plain YAML text, never through AskUserQuestion while

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:ESC | yes | ESC |
| `unit` | string | yes |  |
| `issue` | int | yes |  |
| `category` | enum:category | yes | scope, cost, credentials, security, other |
| `why` | text | yes |  |
| `options` | list | yes |  |
| `recommended` | string | yes |  |
| `blocks` | text | no | what waits |

```yaml
# schema: esc
msg: ESC
unit: u2484
issue: 2484
category: scope
why: The answer changes what ships
options:
  - "Merge now (Recommended)"
  - Wait
recommended: Merge now
```
<!-- schema:end esc -->

<!-- schema:begin orchestrator -->
**orchestrator** (`schema:orchestrator`): The block a child gets in its first prompt and again after every reset. `schema.sh new orchestrator bot=<name> depth=<d> limit=<n> unit=<u> issue=<n>` fills it in.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:ORCHESTRATOR | yes | ORCHESTRATOR |
| `bot` | string | yes |  |
| `unit` | string | yes |  |
| `issue` | int | yes |  |
| `depth` | int | yes | this session's depth |
| `limit` | int | yes | the deepest allowed; a child at depth = limit creates no sessions |
| `flow` | enum:flow | no | bug, bugfix, feature, chore, plan |
| `model` | enum:model | no | opus, sonnet, haiku, fable |
| `effort` | enum:effort | no | low, medium, high, default |
| `rules` | text | yes |  |

```yaml
# schema: orchestrator
msg: ORCHESTRATOR
bot: bot-1
unit: u2484
issue: 2484
depth: 1
limit: 3
rules: |
  Reach only your parent, your siblings and your children. Send every question and every
  message for anyone else to your parent with send_parent_input; it forwards it.
  Messages are the YAML kinds of the schemas directory: q, a, done, clear (validate with
  scripts/autopilot/schema.sh validate <kind> before sending). Ask only what the repo cannot answer.
  A child gets depth+1 and this same block, and only if depth is below limit.
  You own the task end to end: merge your own PR on green, close its issue, mark the task done,
  and only then send the done message to your parent. If your context is large, record your
  state in your ledger and send clear; the parent sends /clear, then resumes you.
```
<!-- schema:end orchestrator -->

<!-- schema:begin ask-done -->
**ask-done** (`schema:ask-done`): Sent once to a session whose PR merged but whose done message never arrived.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:ASK_DONE | yes | ASK_DONE |
| `unit` | string | yes |  |
| `issue` | int | yes |  |
| `pr` | int | yes |  |
| `text` | string | yes |  |

```yaml
# schema: ask-done
msg: ASK_DONE
unit: u2484
issue: 2484
pr: 2550
text: "Send your done message (prs with sha) when your handoff is complete."
```
<!-- schema:end ask-done -->

<!-- schema:begin reset-resume -->
**reset-resume** (`schema:reset-resume`): The one message after /clear: resume the unit and resend the orchestrator block, which /clear dropped.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:RESET_RESUME | yes | RESET_RESUME |
| `unit` | string | yes |  |
| `issue` | int | yes |  |
| `command` | string | yes |  |
| `ledger` | string | yes |  |
| `orchestrator` | orchestrator | yes |  |

```yaml
# schema: reset-resume
msg: RESET_RESUME
unit: u2484
issue: 2484
command: /speckit-autopilot resume
ledger: specs/quick/2026-12-14-2484-schemas.autopilot.yml
orchestrator:
  msg: ORCHESTRATOR
  bot: bot-1
  unit: u2484
  issue: 2484
  depth: 1
  limit: 3
  rules: |
    Reach only your parent, your siblings and your children. Send every question and every
    message for anyone else to your parent with send_parent_input; it forwards it.
    Messages are the YAML kinds of the schemas directory: q, a, done, clear (validate with
    scripts/autopilot/schema.sh validate <kind> before sending). Ask only what the repo cannot answer.
    A child gets depth+1 and this same block, and only if depth is below limit.
    You own the task end to end: merge your own PR on green, close its issue, mark the task done,
    and only then send the done message to your parent. If your context is large, record your
    state in your ledger and send clear; the parent sends /clear, then resumes you.
```
<!-- schema:end reset-resume -->


A plan unit (flow `plan`, [../flows/plan.md](../flows/plan.md)) ends with `plan-done` instead of
`done`: the epic stays open and an `issue`-mode plan has no PR, so no SHA. `schema.sh receive`
picks the kind from `flow`. The old prefix form is
`DONE <unit>: plan complete in issue #<e>, <n> tasks created, epic stays open`.

<!-- schema:begin plan-done -->
**plan-done** (`schema:plan-done`): A plan unit's last message to its parent. The plan is the unit's whole job; the epic stays open. In issue mode no PR is opened, so prs is empty and no SHA is sent.

| Field | Type | Required | Values or note |
|---|---|---|---|
| `msg` | const:DONE | yes | DONE |
| `unit` | string | yes |  |
| `issue` | int | yes | the epic |
| `flow` | enum:flow | yes | bug, bugfix, feature, chore, plan |
| `mode` | enum:plan_mode | yes | issue, file |
| `tracker` | enum:tracker | yes | github, jira |
| `tasks` | list | yes | one task per milestone, in dependency order |
| `prs` | list | yes |  |
| `prs[].pr` | int | yes |  |
| `prs[].sha` | sha | yes | the merge commit of the plan PR (file mode only) |
| `epic_open` | bool | yes | must be true: a plan unit never closes the epic |
| `followups` | list | yes |  |
| `cleanup` | text | yes |  |
| `tokens` | text | no | the Tokens line of the run |

```yaml
# schema: plan-done
msg: DONE
unit: u2485
issue: 2286
flow: plan
mode: issue
tracker: github
tasks:
  - 2601
  - 2602
prs:
  - pr: 2610
    sha: 483fefbad
epic_open: true
followups: []
cleanup: worktree and session removed
```
<!-- schema:end plan-done -->
