# Hand off the design

The documents are on the default branch. Fetch, and check there that the specification, the plan and the task list are
present. Run `micold-flow milestones <issue>`: it names each milestone of the merged list and which one is next.

Comment the list of milestones on the issue, and leave the issue open. Then report the hand-off with `issue` `open`: in
`body` one line for each milestone as the command prints it, then these words with the names of the next one filled in:

    Queue this one task now, unless a task of this issue is on the board: enqueue_task with the same issue,
    title "<feature>: <milestone>", brief "Milestone <id> of <path of the task list> on the default branch. <goal>".
    The next one is named when that task is done.

Put the next milestone in `remaining` too. Without an issue, report `issue` `none` with the same `body` and `remaining`.
A change that this task's own scope still needs goes in `changes_needed`.
