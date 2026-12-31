# Build the milestone

Build the one milestone that your plan names, and no other: use `speckit-implement` for its tasks only, with
`speckit-tdd-run` for the test that fails first. Run the milestone's **Verify** step.

Commit each task and tick it in the task list in the same commit, so that this step, given again, goes on where it stopped.
Update the documentation for users that the milestone ships. A file that no task names is named in the task list, or
listed with its reason in the feature's folder.

A question that only the owner can answer goes to the coordinator with `ask_coordinator`, with options, your
recommendation and the evidence. When the answer has come, call `micold-flow answered`, then `micold-flow next`, and go on with this step. Commit what
does not depend on the answer before you end your turn.

The step is done when every task of the milestone is ticked and committed, and none outside it is.
