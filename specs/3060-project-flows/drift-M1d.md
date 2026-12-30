# Plan drift, M1d

`plan-drift.sh specs/3060-project-flows M1d <first commit of M1d>^`: the milestones of a pull request share its branch, so against
`main` the check also lists the files of M1a to M1c (drift-M1a.md to drift-M1c.md).

| Path | Reason |
|---|---|
| `.gitattributes` | `scripts/flow/**` makes a file that is released, so it belongs to the packaging set, as `packaging/**` does. |
| `flow/seed.sh`, `flow/tests/test_plugin.py` | The action's file is for other projects; the images leave it out, as they do the tests. |

`MISSING`: the check compares no path under `specs/`: `research.md` changed, `contracts/commands.md` needed no change. `flow/.claude-plugin/plugin.json` is named
by T031 as what release-please writes, and `pack.sh`, `micold-flow.py` are the short names of files that the tasks name in full.

## At the close, over all of PR #3077

`plan-drift.sh` for M1a to M1d with the parent of `2d614b0a9` and `2d614b0a9` itself. Changed, and in no task or drift file of the four:

| Path | Reason |
|---|---|
| `scripts/tests/autopilot-references.test.sh` | `flow/tests` and the image check write the skills of an example project, whose names are no references of this repository. |
| `scripts/tests/session-tool-list.test.sh` | `grep -q` in a pipe ended its writer early; found when the suite ran for this pull request. |
| `scripts/tests/site-stage.test.sh` | The guide links to `micold-flow.pyz` of a release; the case stages the pages as the release does. |
