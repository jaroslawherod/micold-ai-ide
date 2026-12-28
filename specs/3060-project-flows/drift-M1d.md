# Plan drift, M1d

`plan-drift.sh specs/3060-project-flows M1d <first commit of M1d>^`: the milestones of a pull request share its branch, so against
`main` the check also lists the files of M1a to M1c (drift-M1a.md to drift-M1c.md).

| Path | Reason |
|---|---|
| `.gitattributes` | `scripts/flow/**` makes a file that is released, so it belongs to the packaging set, as `packaging/**` does. |
| `flow/seed.sh`, `flow/tests/test_plugin.py` | The action's file is for other projects; the images leave it out, as they do the tests. |

`MISSING`: the check compares no path under `specs/`: `research.md` changed, `contracts/commands.md` needed no change. `flow/.claude-plugin/plugin.json` is named
by T031 as what release-please writes, and `pack.sh`, `micold-flow.py` are the short names of files that the tasks name in full.
