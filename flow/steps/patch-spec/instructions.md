# Correct the specification

Change no code in this step.

1. Reproduce the failure on the default branch, without this change. Try the steps of the report and obvious variations of
   them. When you cannot reproduce it, do not guess a fix: ask with `ask_coordinator` for what is missing.
2. Find the specification that owns the behaviour, the folder under `specs/` whose requirements cover it. When there is
   none, or it is right and stays as it is, the flow is not `bugfix`: report the plan as invalid, call
   `micold-flow at plan` and `micold-flow choose`. When the feature of that specification is still being built, ask with
   `ask_coordinator`: another task owns it.
3. Write the bug record with the skill `speckit-bugfix-report`, in that specification, with the root cause and any task
   that is ticked and not done. Name it `bugs/BUG-<issue>.md` by the number of the issue, not by the next free number, so
   that two tasks never take the same one.
4. Correct the specification, plan and tasks with `speckit-bugfix-patch`, then check it with `speckit-bugfix-verify`.
5. When the fix adds behaviour that the specification never intended, or the patch adds more than 10 tasks, this is a
   feature: report the plan as invalid, and choose the flow anew.
6. Commit the record and the patch.

When the answer to a question has come, call `micold-flow answered`, then `micold-flow next`, and go on with this step.
