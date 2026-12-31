# A check of the pull request failed

Class each failed check before you change anything or run anything again. Read its log with `gh`. A project's step that ran
before this one and gave a verdict wins over your own reading.

| Class | When | What you do |
|---|---|---|
| Code | The failure follows from the change, or you cannot tell. | Fix it, and add a test where none caught it. Never run it again before a fix. |
| Known flaky | The project's own record or an open issue names this test or check with this failure. One that only looks unrelated is not. | Run it again once. |
| CI trouble | A line of the log shows that a runner, a network or a service failed. | Run it again at once, at most twice. |

When checks of several classes failed and one is code, handle all as code. Do not switch a test off and do not raise its
limits to hide a failure.

A code failure that is on the default branch too, without this change, is not yours to fix unasked: change nothing for
it, and ask your coordinator with `ask_coordinator` and the evidence.

When the answer to a question has come, call `micold-flow answered`, then `micold-flow next`, and go on with this step.

To run a check again, for the pull request `<n>` and the check's name:

```bash
"$MICOLD_FLOW_PROGRAM" rerun <n> --check "<name>" --class ci --evidence "<the line of the log>"
"$MICOLD_FLOW_PROGRAM" rerun <n> --check "<name>" --class flaky --issue <number> --evidence "<the line of the log>"
```

For a flaky test that only the project's record names, leave out `--issue` and put the record's line into the evidence as
`<file>:<line>`. Add `--go-on` to the first repeat after the owner let the task go on, and to no other. The command writes
the class and the evidence on the pull request and counts the repeats. When it refuses, do what it says: ask your
coordinator with the evidence, or treat the failure as code. When it did not reach GitHub, call it again.

Then report:

- **After a fix:** commit and push, and report the pull request with `report_pr`, never `report_done`: the pull request
  is still open.
- **After a repeat:** report the pull request with `report_pr` and end your turn. Do not wait for the result: the checks
  are watched for you. A report that is refused because the old failure is still shown means the new run is not listed
  yet: report again, and ask for no other repeat.
