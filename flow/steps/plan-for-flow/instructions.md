# Write the plan of the flow

Read the code and the specifications that speak of the behaviour first; change nothing yet. Then write a short plan in
Markdown. It says what will be different when the task is done, how each acceptance line of the issue will be shown, what
is unclear or risky, and what the chosen flow asks for:

- **bug**: the cause, as a file and a mechanism and not a symptom; the test that fails now for that reason; the least
  change that fixes it.
- **bugfix**: the specification that owns the behaviour and what in it is wrong or missing; how the failure is
  reproduced; the test and the fix.
- **chore**: the files that change; how the change is proven; why nothing a user sees changes.
- **plan**: the milestones that you see and what each delivers, and the questions that the repository does not settle. An epic
  that is one deliverable gets no plan: the flow is chosen anew (below).
- **design**: which documents the task writes, the stories that the feature has, the doubts that the repository does not
  settle. A design writes no product code.
- **milestone**: which milestone the task builds, from `micold-flow milestones <issue>` (the one the brief names, else the
  next): its tasks, its deliverable and its **Verify** step, and whether it is the closing one.

Leave out what the issue already says. Do not ask what the repository answers. A question that only the owner can answer
goes to the coordinator with `ask_coordinator`, all of them at once, with options, your recommendation and the evidence;
when the answer has come, call `micold-flow answered`, then `micold-flow next`, and go on with this step.

When the flow itself does not fit what you found, do not bend the plan to it: call `micold-flow choose`, then
`micold-flow next`, and the flow is chosen anew. When the plan is already handed in, first report it as invalid, as your
instructions say.

The plan is handed in after this action and its review, not in this step.
