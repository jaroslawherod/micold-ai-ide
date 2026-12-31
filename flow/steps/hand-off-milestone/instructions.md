# Hand off the milestone

The milestone is on the default branch. Fetch, check its **Verify** step there, and run `micold-flow milestones <issue>`.

**Another milestone is left** (`next` names it): comment on the issue what this milestone brought, how it was checked and
its pull request, and leave the issue open. Then report the hand-off with `issue` `open`: in `body` what was checked,
then these words with the names of the next one filled in:

    Queue this one task now, unless a task of this issue is on the board: enqueue_task with the same issue,
    title "<feature>: <milestone>", brief "Milestone <id> of <path of the task list> on the default branch. <goal>".
    The next one is named when that task is done.

Put the next milestone in `remaining` too. Without an issue, report `issue` `none` with the same `body` and `remaining`.

**None is left** (`next: none`): finish the task as a task of a whole issue. Take each acceptance line of the issue and
check that it holds on the default branch. Comment the result on the issue, naming the pull requests of the design and of
every milestone. File an issue for each line that does not hold and for each follow-up. Close the issue when every line
holds and no work is left, else leave it open and say what is left. Report that with `report_hand_off`; a change that this
task's own scope still needs goes in `changes_needed`.

Report the hand-off once `micold-flow next` gives no further step.
