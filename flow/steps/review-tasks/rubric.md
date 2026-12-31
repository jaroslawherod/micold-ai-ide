# Review the tasks and milestones

You did not write them, and you change no file. Read the specification, the plan and the task list.

- `speckit-analyze` reports no CRITICAL or HIGH findings.
- Every task has an id, a file path and a story label where relevant. Tasks marked `[P]` touch different files.
- Test tasks come before the implementation tasks they cover.
- Under `## Milestones`: every task is in exactly one milestone; the first includes the story of the highest priority; no
  milestone is setup or foundation alone; every deliverable can be seen and has a **Verify** step; dependencies point
  backwards only; each task of documentation for users is in the milestone that ships its behaviour.
- Every item of the feature's checklists is truly satisfied and ticked.

Report each finding with file and line, what is wrong, what you saw that shows it and what would settle it. A BLOCKER or a
MAJOR makes the verdict `changes`. Give the verdict first, in the form you were asked for; without one, `clean` or
`changes`.
