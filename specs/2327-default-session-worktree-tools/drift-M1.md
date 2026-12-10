# Plan drift, M1

`scripts/autopilot/plan-drift.sh` reports three planned paths the diff does not touch. Each is
named by a task only as something to check or run, not to edit:

| Path | Why untouched |
|---|---|
| `.specify/templates/plan-template.md` | T025 checks it; it names no Default refusal, so no edit is required. |
| `quickstart.md` | Named in tasks as the text checks to run; the M1 review fix only extended one grep. |
| `scripts/build-lock.sh` | Named as the command that runs the targeted tests, not a file to change. |
