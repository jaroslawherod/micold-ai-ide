# Plan drift, M1b

`plan-drift.sh specs/3060-project-flows M1b 1f2d58c15`: the milestones of a pull request share its branch, so against `main` the
check also lists the files of M1a (drift-M1a.md).

| Path | Reason |
|---|---|
| `flow/steps/build/`, `flow/steps/hand-off/`, `flow/steps/on-changes/`, `flow/steps/on-conflict/`, `flow/steps/on-red/`, `flow/steps/open-pr/`, `flow/steps/ready/`, `flow/steps/review/`, `flow/steps/write-plan/` | T018 names them as `flow/steps/<name>/`: a `step.toml` and its text each. |
| `flow/tests/mistakes/` | T014 names it: a project and its `expected.txt` for each row. |
| `flow/tests/test_mistakes.py` | T014: the tests that read those projects, and the limits. |
| `flow/tests/support.py` | T013 to T016: the project that each test file makes. |
| `flow/tests/test_plugin.py` | T018: the seed layout holds the steps and the preset too. |

`MISSING`: `contracts/flow-files.md`, `contracts/commands.md` and `contracts/bundle.md` are this feature's own; the check
compares no path under `specs/`. They changed with the milestone: texts of mistakes the table had no row for, and the fields of a step (D31).
