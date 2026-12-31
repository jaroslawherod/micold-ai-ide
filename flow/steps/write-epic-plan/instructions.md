# Write the plan of the epic

The epic is the issue of this task. Read its title, text and labels, the code and the specifications that speak of it. Write
no code and build no milestone. A question that the repository settles is a decision of the plan, with the evidence. One
that only the owner can answer goes to the coordinator with `ask_coordinator`, all of them at once, with options and your
recommendation; when the answer has come, call `micold-flow answered`, then `micold-flow next`, and go on with this step.
Guess nothing.

An epic that is one deliverable, one flow and one pull request, gets no plan: report the plan of the task as invalid, as
your instructions say, then call `micold-flow choose`, then `micold-flow next`.

## Where it stands

- In the epic's text, between the two marker lines below. Every byte outside them stays as it is. A plan section that is
  there already is edited, not added a second time, and what stands in its column `Task` stays. Write the text back with
  `gh api -X PATCH "repos/{owner}/{repo}/issues/<n>" -F "body=@<file>"`.
- With the label `plan:file`: the same section in `specs/<n>-<name>/plan.md`, committed. The epic's text stays as it is.

## Its form

```
<!-- plan:start -->
## Plan

### Goal
### Scope
### Out of scope
### Dependency order
### Risks
### Decisions
### Milestones

| ID | Milestone | Flow, effort | Depends on | Task |
|---|---|---|---|---|
| M1 | <title> | feature, default | - | - |
| M2 | <title> | chore, low | M1 | - |

#### M1 <title>

<goal: what a user or developer can see on the default branch after it is merged>

**Acceptance**
- <an observable result>

**Tests**
- <the suite or command that shows it>
<!-- plan:end -->
```

A part with nothing to say reads `None.`. Each milestone has its own section under its title, as in the table.

## Its milestones

- At most 12, and as few as can be: one milestone is one task and one pull request, so merge what cannot be seen on its
  own, and split only along an acceptance line when a task would be too large. A larger epic is two plans.
- Each builds and its tests pass with only the milestones it depends on merged. It depends on earlier ones only, so the
  order of the table is a valid order of work; `Dependency order` says in words what can run side by side.
- Its flow is the one that its task will run, chosen from what it changes: `bug`, `bugfix`, `feature` or `chore`, never
  `plan`. Its effort is `low`, `medium`, `high` or `default`.
- Its tests stand with it: for each acceptance line, what proves it.
- Together they cover the scope, and nothing outside it.

End by running `"$MICOLD_FLOW_PROGRAM" epic check <n>`, and correct what it names until it finds nothing.
