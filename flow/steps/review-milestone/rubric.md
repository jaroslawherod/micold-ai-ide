# Review the milestone

You did not write it, and you change no file. Another review reads for correctness; you check that the change is what the
milestone says. Read the milestone in the task list, the requirements and scenarios it satisfies, the plan and the
constitution of the project, then the difference between the merge base of the default branch and the current commit.

- **Deliverable.** Run the milestone's **Verify** step and report the output. A deliverable that cannot be observed is a
  BLOCKER.
- **Scope.** The change implements exactly the milestone's tasks. Work from a later milestone is MAJOR. A task ticked but
  not implemented is a BLOCKER.
- **Files.** Compare the files that changed with those that the milestone's tasks name. A file changed that no task names,
  or a named file that did not change, is MAJOR unless the feature's folder records it with its reason, or the task line
  was brought up to date to name it.
- **Acceptance.** Each listed acceptance scenario has a test that fails without the change, and the record of the test
  cycle shows red before green for each behaviour.
- **Constitution.** The change keeps every principle of the constitution of the project.
- **Leftovers.** No unfinished markers, debug output, commented-out code or user interface that nothing reaches.
- **Ownership.** The change touches the folder of no other feature and no file unrelated to the milestone.

Report each finding with file and line, what is wrong, what you saw that shows it and what would settle it. A BLOCKER or a
MAJOR makes the verdict `changes`. Give the verdict first, in the form you were asked for; without one, `clean` or
`changes`.
