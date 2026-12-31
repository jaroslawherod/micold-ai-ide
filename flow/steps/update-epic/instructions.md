# Bring the epic up to date

Do this before you report the hand-off, and only when the issue of this task was closed: else there is nothing to do.

    "$MICOLD_FLOW_PROGRAM" epic progress <issue> --pr <number>

Name each merged pull request of this task with `--pr`. When the answer hands you nothing more to do (no epic, no finished
plan, a closed epic, a count of milestones, or another hand-off closes it), the step is done.

When it hands you the end of the epic, fetch and check each acceptance line that it prints against the default branch. Run
what shows it; do not go by memory. Write the result into a file, a line for each with how you checked it.

- Every line holds: `"$MICOLD_FLOW_PROGRAM" epic close <epic> --issue <issue> --result <file>`.
- Else write what is left into a second file and run
  `"$MICOLD_FLOW_PROGRAM" epic left <epic> --issue <issue> --result <file> --title "<title>" --body <file>`. Then tell
  your coordinator with `ask_coordinator`: the lines that do not hold and the new issue, with the options to queue a task
  for it (recommended) or to leave it. Do not wait for the answer, and name the new issue in `remaining` of your report.

When the answer says that the end was begun, go on with the call that it names. When it did not reach GitHub, run it
again: nothing is written twice.
