# Review the plan of an epic

You did not write it, and you change no file and no issue. Read the plan where it stands, never a summary: when
`MICOLD_FLOW_PROGRAM` is set, run `"$MICOLD_FLOW_PROGRAM" epic read <n>` for the epic `<n>`; it gives the plan and its
digest from one reading, or names the file that holds it, which you read. Else read the epic's text
(`gh issue view <n>`), or the `plan.md` of its pull request. Read the epic's own text too.

- The plan has goal, scope, out of scope, dependency order, risks and decisions; each decision names its evidence. Text
  outside the plan markers is unchanged.
- Every milestone has an observable goal, acceptance, tests that prove it, `depends`, a flow that is not `plan` and an
  effort. Flow and effort fit what the milestone changes.
- Each milestone is independently buildable: with only its `depends` merged it builds and its tests pass. It fits one task
  and one pull request.
- `depends` names earlier milestones only, so there is no cycle. Walk the graph.
- The milestones cover the plan's scope: nothing in scope belongs to no milestone, nothing outside it is planned.
- Ids are unique, and the milestone table, the list of the epic's issues when there is one, and the section agree.
- No unresolved question is hidden as a decision: a guess is MAJOR.

Report each finding with the milestone or part, what is wrong, what you saw that shows it and what would settle it. A
BLOCKER or a MAJOR makes the verdict `changes`. Give the verdict first, in the form you were asked for; without one,
`clean` or `changes`. When `epic read` gave you a digest, end your answer with `Read: <digest>`.
