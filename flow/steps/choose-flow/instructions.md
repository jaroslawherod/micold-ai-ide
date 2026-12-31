# Choose the flow

Read the brief and, when the task has an issue, its title, text and labels (`gh issue view <n> --json title,body,labels`).
Choose exactly one flow before anything is planned or built.

| Flow | For | Its pull request holds |
|---|---|---|
| `bug` | broken behaviour that no specification covers, or whose specification is right and stays as it is | a test that failed first, and the fix |
| `bugfix` | broken behaviour that its specification describes wrongly or misses, or counts as built when it is not | the bug record, the corrected specification, test and fix |
| `design` | a feature without a merged design | specification, plan and tasks with milestones |
| `milestone` | one milestone of a merged design | its code, tests and ticked tasks; the closing one also what closes the specification |
| `chore` | CI, build, tools, tests, documentation: nothing a user sees | the change |
| `plan` | an epic | none, or the plan as a file when the issue asks for it |

A specification is a folder under `specs/`; read the ones that speak of the behaviour before you say that none does.

For a feature, run `micold-flow milestones <issue>`: it reads the task list on the default branch. When it lists a
milestone that is not merged, the design is merged and the flow is `milestone`, for the one that the brief names, else the
next one; a brief that asks for the first milestone that is not merged means that one. When it has no such list, the flow
is `design`.

When every milestone is merged (`next: none`), the feature is built and its design is not written again by itself: unless
the brief asks for a further design, ask the coordinator, with the options to cancel this task, check the issue's
acceptance lines on the default branch and close it (recommended), or a further design of this issue.

## In this order; the first that decides wins

1. What the brief names.
2. The `flow:*` label.
3. The type label. It counts only when there is no `flow:*` label.
4. The text.

| Label | Means |
|---|---|
| `flow:bug`, `flow:bugfix`, `flow:chore`, `flow:plan` | the flow of that name |
| `flow:feature` | `milestone` when the design is on the default branch, else `design` |
| `plan:issue`, `plan:file` | for `plan`: where the plan is kept; the issue when neither is there |
| `bug` | `bug` or `bugfix`: `effort:low` means `bug`; `effort:high` means `bugfix` when a specification owns the behaviour, else ask; without either, the text decides between the two |
| `enhancement` | as `flow:feature` |
| `documentation`, `chore` | `chore` |
| `effort:low`, `effort:high` | no flow, except beside `bug` as above; for a `chore`, `effort:high` lifts the size limit |
| any other | nothing |

## Ask when it is a contradiction

These are contradictions, and must be asked, once and before a plan:

- two `flow:*` labels
- both `effort:*` labels
- without a `flow:*` label, two type labels that mean different flows
- a flow named by the brief or a label that plainly does not fit the text (a `bug` that asks for new behaviour, a `chore` that changes what a user sees)
- a text that fits two flows
- a bug where it is unclear which specification owns it

What the brief names over a label, and `flow:*` over a type label, is no contradiction. A brief that names a flow settles two `flow:*` labels too.

Ask with `ask_coordinator`: one question, the flows that fit as options, the one you recommend first, and the evidence
(the labels and the lines of the text). Put every open question about the choice into it. Do not guess and do not plan
before the answer. When nothing else is left, end your turn; when the answer has come, call `micold-flow answered`, then
`micold-flow next`, and go on with this step.

## Record the choice

1. Call `micold-flow flow <name> <why>`, where `<why>` is `brief`, `label`, `text` or `answer`: what decided.
2. When the task has an issue, give it exactly one flow label: `flow:feature` for `design` and for `milestone`, else
   `flow:` and the name of the flow. Remove each other `flow:*` label, and leave type and effort labels as they are:

       gh api -X POST "repos/{owner}/{repo}/issues/<n>/labels" -f "labels[]=flow:<name>"
       gh api -X DELETE "repos/{owner}/{repo}/issues/<n>/labels/flow:<other>"

This step alone writes the flow label. Without an issue, write no label.
