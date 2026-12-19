# Plan drift, M1

`plan-drift.sh` lists these paths as `MISSING`. Each is named by a task as something to run or to
check against, not to change, so the diff leaves it untouched:

| Path | Task | Reason |
|---|---|---|
| `scripts/autopilot/schema.sh` | T001 | run (`schema.sh drift --fix`), not edited |
| `scripts/tests/autopilot-queue.test.sh`, `autopilot-queue.test.sh` | T002, T008 | run to show `queue.py` stays green after the lock moved; no new case needed |
| `autopilot-schema-drift.test.sh` | T008 | run only |
| `contracts/resume-command.md` | T007, T009, T010 | the contract `resume.md` is checked against; unchanged |

The `orchestrator-bot/` paths of the plan moved to `.claude/skills/coordinator/` with the rename on
`main` (#2690) after the plan merged (decision D2); the task lines name the new paths.
