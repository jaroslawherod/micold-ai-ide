# Plan drift, M1c

`plan-drift.sh specs/3060-project-flows M1c 76b1773eb`: the milestones of a pull request share its branch, so against `main` the
check also lists the files of M1a and M1b (drift-M1a.md, drift-M1b.md).

| Path | Reason |
|---|---|
| `flow/bin/micold-flow` | runner.md: the worker calls the program with its full path. `python3 -m` needs a variable that the branch's settings can change. |
| `flow/micold_flow/process.py`, `flow/micold_flow/worktrees.py` | T026: what the runner asks of the system and of Git, apart from its decisions. |
| `flow/steps/build/step.toml`, `flow/steps/on-changes/step.toml`, `flow/steps/on-conflict/step.toml`, `flow/steps/on-red/step.toml`, `flow/steps/write-plan/step.toml` | D36: limits long enough for the work. |
| `flow/steps/write-plan/instructions.md` | D35: the plan is handed in after its review. |
| `flow/tests/bundles/1/bundle.json`, `flow/tests/bundles/1/context.json`, `flow/tests/bundles/1/journal.json` | T028 names the folder. |
| `flow/tests/runner/test_formats.py` | T028: the test that reads each format. |
| `flow/tests/runner/__init__.py`, `flow/tests/runner/stand.py` | T022 to T025, T028: the task that each test file makes. |
| `flow/tests/test_plugin.py` | The seed layout holds `bin/micold-flow`, executable. |

`MISSING`: the check compares no path under `specs/`; `contracts/runner.md` and `contracts/flow-files.md` changed with D34 to D38.
`flow.test.sh` needed no change, since it finds each test below `flow/tests`.
