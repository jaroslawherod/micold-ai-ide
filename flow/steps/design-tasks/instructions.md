# Cut the tasks and milestones

Use `speckit-tasks`, then `speckit-tdd-plan`, then `speckit-analyze`, and fix what the last one finds. When the plan itself
is wrong, fix the plan and say so.

A **milestone** is what one task of the board builds and one pull request brings to the default branch: after its merge,
something new works that someone can see. Cut few and large ones:

- The first milestone holds the setup, the foundation and the user story of the highest priority; setup or foundation alone
  is no milestone. Each further story is one milestone; join neighbouring ones when that is still one review.
- Split a story only when its change would be too large for one review, along an acceptance scenario.
- A milestone relies on earlier ones only. Its tests and the documentation for users of what it ships are its own tasks.
- A last phase that changes no code is no milestone: the closing one does its tasks.

Write them in the task list, under `## Milestones`, one heading each:

    ### M1 — <short name>

    - **Tasks**: T001–T009
    - **Deliverable**: <one sentence: what someone can see on the default branch after the merge>
    - **Satisfies**: <scenarios and requirements>
    - **Verify**: <the command or test that shows the deliverable>

Every task is in exactly one milestone. The list of one small feature has one milestone.

Close each checklist of the feature: tick an item only when the documents satisfy it, else fix them. Commit. No product
code.

Then check the form with `micold-flow milestones <issue> --ref HEAD`, which reads what is committed, names each milestone
and refuses one whose tasks do not exist. Correct what it refuses and commit the corrections.
