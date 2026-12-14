# Rubric: epic plan (plan flow)

The reviewer reads the plan where it lives (`gh issue view <epic>` for `issue` mode, the PR's
`plan.md` for `file` mode), never a summary.

- The plan has goal, scope, out of scope, dependency order, risks and decisions; each decision names
  its evidence. Text outside the plan markers is unchanged.
- Every milestone has an observable goal, acceptance, tests that prove it, `depends`, a flow that is
  not `plan` and an effort. Flow and effort fit what the milestone changes.
- Each milestone is independently buildable: with only its `depends` merged it builds and its tests
  pass. It fits one unit's cap (one PR).
- `depends` names earlier milestones only, so there is no cycle. The reviewer walks the graph.
- The milestones cover the plan's scope: nothing in scope belongs to no milestone, nothing outside
  it is planned.
- Ids are unique and the milestone table, the task list and the section agree.
- No unresolved question is hidden as a decision: a guess is MAJOR.
