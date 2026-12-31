# Contract: the program with a named flow, and the runtime

Adds to [#3060's runner.md](../../3060-project-flows/contracts/runner.md) and [#3061's steps.md](../../3061-visible-steps/contracts/steps.md). All of it holds for a flow of format 2 only; one of format 1 gets
today's answers word for word.

## Calls

| Call | Does | Refused |
|---|---|---|
| `flow <name> [brief\|label\|text\|answer]` | keeps flow and reason | a name that `flows` lacks; outside `choose-flow`, unless no flow is known |
| `done choose-flow/<n>` | as today | before `flow` was called |
| `choose` | in Plan: forgets the flow, gives `choose-flow` again, then `write-plan`; the column stays Plan | in another column (`report the plan as invalid first`); while a step runs |
| `answered` | as today; also without a stop, when a prompt or skill step is in hand: the coordinator's answer has come, the step gets its whole time again, no attempt is counted | for a command or a review in hand, or nothing in hand |
| `at plan` | as today; the answer adds: when the flow itself does not fit, call `choose` | |

## Answers

| When | Answer |
|---|---|
| Implement is through and *no pull request* (below) holds | `wait: report that the work is done`: call the tool `report_done` with `succeeded` and what was done, without a pull request; then end the turn |
| Implement is through in every other case | `wait: report the pull request`, as today; after a return with `again` |
| a step with `of` is given and files are uncommitted | the line that `check` and `review` have today |
| `done` or `verdict clean` of a step with `of` | refused while files are uncommitted; else passed, and the commit to make now: `git commit --allow-empty` with the trailer `Micold-Flow-Passed: <step> <digest>`; `<step>` is the step's name, which stays when the numbering of a flow changes |

**No flow chosen** (`flow` in the journal is `default` under a preset with named flows, for example after a lost journal): the answer is neither line above but the call `flow <name>`, as at `choose-flow`; `report_done` is never asked then.

**No pull request** holds when a flow is chosen and all of these do:

1. `returned` in the journal is null: a task that came back has a pull request, whatever steps this visit gave.
2. Each step of `open-pr` with part `default` fails its condition for `flow` or for `labels`. A condition for `paths` does not count: a pull request without such a file is still one.
3. No step of `open-pr` with part `replace` passed in this visit.

A project's `before` and `after` do not count. An unconditional `replace` and a `skip` of `open-pr` would take the default steps out of the bundle, and with them what 2 reads, so the
check refuses both for a preset with named flows ([preset.md](preset.md)). `returned merged` begins a new visit with `returned` null; its flow has a step of `open-pr` that applies, so the pull
request is asked for.

**An answer that comes late.** A step that asks (`choose-flow`, `clarify`, `triage-red` and others) tells in its text: when the answer has come, call `answered`, then `next`, and go on with the step where it
was. A new session gives the step its time anyway, as today. A worker that called `done` too late and was stopped has its answer already: it calls `answered`, `next` and `done`, and does not ask again.

## Work that is already there

`digest`: SHA-256 over path and blob of the files that match `of`, are tracked at `HEAD` and differ from the merge base with the default branch. No such file: no digest, the step runs.
A step does not apply, with code `unchanged`, when a commit between merge base and `HEAD` has the trailer for it, or for a later step of the action with the same `of` that applies to this flow, with the
digest of now. It is asked each time a step is looked for, so a changed document brings its review back. In one visit the marks count as today: a correction during a later review
starts no earlier review again; `review-documents` reads all of them at the end.

## Journal (format 1, optional keys)

| Key | Meaning |
|---|---|
| `flow` | as today; `default` means none was chosen |
| `flow_why` | the reason |
| `choosing` | `choose` was called and `choose-flow` has not passed yet |
| `rounds` | by step of kind `review`: `{clean, changes}`, each verdict that counted, over all visits |

## Report and view

`StepsReport` gets `flow` (null for `default`) and `rounds`; both have a default, so a daemon from before is understood. `StepsView` gets `flow`, `flows` (whether the preset has named ones) and `rounds`, `StepsRow` and
`ShortSteps` get `flow`. `LeftOut` gets `other_flow` and `no_flow_yet`.

- A step whose `when.flow` does not hold for the chosen flow is `left_out { other_flow }`, whatever its last result. Without a chosen flow it is `left_out { no_flow_yet }`.
- `missing`: a left-out step for one of these reasons is never missing. Without a chosen flow the step of `choose-flow` is missing, as *never ran*, beside the required steps for all flows.
- `for_client` drops the steps of both reasons, and an action that had steps and keeps none.
- `rounds` of a task: those of the report, and those that its last view of an earlier journal or start had. `record_steps` adds them when it stores the first view of a new one.

`PROTOCOL_VERSION` stays: the report is a JSON text whose new keys are optional.

## Hand-off

- Prompt, for a task whose flow has format 2, behind the time limit: `Put this line into your comment on the issue as it is: "Tokens: input <n>, cache write <n>, cache read <n>, output <n>; review rounds: <n>
  (<step> <n>, …). Before this hand-off."` Without recorded tokens: `Tokens: not recorded`. *At least* stands before the numbers when the view says so.
- `hand_off_given_up`: `next` is `given_up[flow]` of the stored bundle when it is there, else today's text.
- `issue_left_open`: unchanged; the worker's report is in `report`.

What the preset's reports end with, so that a coordinator can act on them alone:

```text
Queue this one task now, unless a task of this issue is on the board: enqueue_task with the same issue,
title "<feature>: <milestone>", brief "Milestone M2 of specs/123-name/tasks.md on the default branch. <goal>".
The next one is named when that task is done.
```

The report of a design lists all milestones, one line each, before that.
