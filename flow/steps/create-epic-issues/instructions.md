# Create the issues of the epic

The plan was reviewed and sealed, and a plan kept as a file is on the default branch. Fetch first, then run:

    "$MICOLD_FLOW_PROGRAM" epic issues <n>

It creates one issue for each milestone, with labels, parent and what blocks it, lists them in the epic and writes
`plan: done, milestones: 0/<total>`. It creates only what is missing: when it did not reach GitHub, run it again. When it
refuses, do what it says.

Leave the epic open. Check no acceptance line of the epic now and file no issue for one that does not hold: nothing is
built yet. The hand-off that closes the last issue of the epic checks them.

Then report the hand-off with `issue` `open`: in `body` the `TASK` lines as the command printed them, in their order of
dependency, and in `remaining` each of these issues.
