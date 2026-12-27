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
| `scripts/tests/flow-plugin-smoke.test.sh` | A fix for M1a's review (round 2), in one commit with M1b's fixes. |

`MISSING`: `contracts/flow-files.md`, `contracts/commands.md` and `contracts/bundle.md` are this feature's own; the check
compares no path under `specs/`. They changed with the milestone: texts of mistakes the table had no row for, and the fields of a step (D31).

Each file of those folders, which the check wants by name:

```text
flow/steps/build/instructions.md
flow/steps/build/step.toml
flow/steps/hand-off/instructions.md
flow/steps/hand-off/step.toml
flow/steps/on-changes/instructions.md
flow/steps/on-changes/step.toml
flow/steps/on-conflict/instructions.md
flow/steps/on-conflict/step.toml
flow/steps/on-red/instructions.md
flow/steps/on-red/step.toml
flow/steps/open-pr/instructions.md
flow/steps/open-pr/step.toml
flow/steps/ready/instructions.md
flow/steps/ready/step.toml
flow/steps/review/rubric.md
flow/steps/review/step.toml
flow/steps/write-plan/instructions.md
flow/steps/write-plan/step.toml
flow/tests/mistakes/absolute/.micold/flow/flow.toml
flow/tests/mistakes/absolute/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/absolute/expected.txt
flow/tests/mistakes/action-no-table/.micold/flow/flow.toml
flow/tests/mistakes/action-no-table/expected.txt
flow/tests/mistakes/actions-no-table/.micold/flow/flow.toml
flow/tests/mistakes/actions-no-table/expected.txt
flow/tests/mistakes/bad-mcp/.micold/flow/flow.toml
flow/tests/mistakes/bad-mcp/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/bad-mcp/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/bad-mcp/expected.txt
flow/tests/mistakes/content/.micold/flow/flow.toml
flow/tests/mistakes/content/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/content/expected.txt
flow/tests/mistakes/editing-tool/.micold/flow/flow.toml
flow/tests/mistakes/editing-tool/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/editing-tool/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/editing-tool/expected.txt
flow/tests/mistakes/empty/.micold/flow/flow.toml
flow/tests/mistakes/empty/expected.txt
flow/tests/mistakes/entry/.micold/flow/flow.toml
flow/tests/mistakes/entry/expected.txt
flow/tests/mistakes/harness-key/.micold/flow/flow.toml
flow/tests/mistakes/harness-key/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/harness-key/expected.txt
flow/tests/mistakes/harness-no-table/.micold/flow/flow.toml
flow/tests/mistakes/harness-no-table/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/harness-no-table/expected.txt
flow/tests/mistakes/link/.micold/flow/flow.toml
flow/tests/mistakes/link/.micold/flow/steps/mine/do.md
flow/tests/mistakes/link/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/link/README.md
flow/tests/mistakes/link/expected.txt
flow/tests/mistakes/minutes-121/.micold/flow/flow.toml
flow/tests/mistakes/minutes-121/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/minutes-121/expected.txt
flow/tests/mistakes/minutes-hand-off/.micold/flow/flow.toml
flow/tests/mistakes/minutes-hand-off/.micold/flow/steps/mine/do.md
flow/tests/mistakes/minutes-hand-off/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/minutes-hand-off/expected.txt
flow/tests/mistakes/minutes-text/.micold/flow/flow.toml
flow/tests/mistakes/minutes-text/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/minutes-text/expected.txt
flow/tests/mistakes/minutes-zero/.micold/flow/flow.toml
flow/tests/mistakes/minutes-zero/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/minutes-zero/expected.txt
flow/tests/mistakes/no-file/.micold/flow/flow.toml
flow/tests/mistakes/no-file/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/no-file/expected.txt
flow/tests/mistakes/no-kind/.micold/flow/flow.toml
flow/tests/mistakes/no-kind/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/no-kind/expected.txt
flow/tests/mistakes/no-mcp/.micold/flow/flow.toml
flow/tests/mistakes/no-mcp/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/no-mcp/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/no-mcp/expected.txt
flow/tests/mistakes/no-preset/.micold/flow/flow.toml
flow/tests/mistakes/no-preset/expected.txt
flow/tests/mistakes/no-skill/.micold/flow/flow.toml
flow/tests/mistakes/no-skill/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/no-skill/expected.txt
flow/tests/mistakes/no-step/.micold/flow/flow.toml
flow/tests/mistakes/no-step/.micold/flow/steps/review/rubric.md
flow/tests/mistakes/no-step/.micold/flow/steps/review/step.toml
flow/tests/mistakes/no-step/expected.txt
flow/tests/mistakes/nul-step/.micold/flow/flow.toml
flow/tests/mistakes/nul-step/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/nul-step/expected.txt
flow/tests/mistakes/nul/.micold/flow/flow.toml
flow/tests/mistakes/nul/.micold/prompts/worker.md
flow/tests/mistakes/nul/expected.txt
flow/tests/mistakes/outside/.micold/flow/flow.toml
flow/tests/mistakes/outside/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/outside/README.md
flow/tests/mistakes/outside/expected.txt
flow/tests/mistakes/placeholder-replacing/expected.txt
flow/tests/mistakes/placeholder/expected.txt
flow/tests/mistakes/server-form/.mcp.json
flow/tests/mistakes/server-form/.micold/flow/flow.toml
flow/tests/mistakes/server-form/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/server-form/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/server-form/expected.txt
flow/tests/mistakes/server-name/.mcp.json
flow/tests/mistakes/server-name/.micold/flow/flow.toml
flow/tests/mistakes/server-name/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/server-name/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/server-name/expected.txt
flow/tests/mistakes/servers-no-object/.mcp.json
flow/tests/mistakes/servers-no-object/.micold/flow/flow.toml
flow/tests/mistakes/servers-no-object/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/servers-no-object/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/servers-no-object/expected.txt
flow/tests/mistakes/several/.micold/flow/flow.toml
flow/tests/mistakes/several/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/several/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/several/expected.txt
flow/tests/mistakes/skill-name/.micold/flow/flow.toml
flow/tests/mistakes/skill-name/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/skill-name/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/skill-name/expected.txt
flow/tests/mistakes/skip-reason/.micold/flow/flow.toml
flow/tests/mistakes/skip-reason/expected.txt
flow/tests/mistakes/skip-refused/.micold/flow/flow.toml
flow/tests/mistakes/skip-refused/expected.txt
flow/tests/mistakes/skip-replace/.micold/flow/flow.toml
flow/tests/mistakes/skip-replace/expected.txt
flow/tests/mistakes/syntax-step/.micold/flow/flow.toml
flow/tests/mistakes/syntax-step/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/syntax-step/expected.txt
flow/tests/mistakes/syntax/.micold/flow/flow.toml
flow/tests/mistakes/syntax/expected.txt
flow/tests/mistakes/tool-name/.mcp.json
flow/tests/mistakes/tool-name/.micold/flow/flow.toml
flow/tests/mistakes/tool-name/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/tool-name/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/tool-name/expected.txt
flow/tests/mistakes/tool-server/.mcp.json
flow/tests/mistakes/tool-server/.micold/flow/flow.toml
flow/tests/mistakes/tool-server/.micold/flow/steps/mine/rubric.md
flow/tests/mistakes/tool-server/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/tool-server/expected.txt
flow/tests/mistakes/types/.micold/flow/flow.toml
flow/tests/mistakes/types/expected.txt
flow/tests/mistakes/unknown-action/.micold/flow/flow.toml
flow/tests/mistakes/unknown-action/expected.txt
flow/tests/mistakes/unknown-effort/.micold/flow/flow.toml
flow/tests/mistakes/unknown-effort/.micold/flow/steps/mine/do.md
flow/tests/mistakes/unknown-effort/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/unknown-effort/expected.txt
flow/tests/mistakes/unknown-flow/.micold/flow/flow.toml
flow/tests/mistakes/unknown-flow/expected.txt
flow/tests/mistakes/unknown-key-step/.micold/flow/flow.toml
flow/tests/mistakes/unknown-key-step/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/unknown-key-step/expected.txt
flow/tests/mistakes/unknown-key/.micold/flow/flow.toml
flow/tests/mistakes/unknown-key/expected.txt
flow/tests/mistakes/unknown-kind/.micold/flow/flow.toml
flow/tests/mistakes/unknown-kind/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/unknown-kind/expected.txt
flow/tests/mistakes/unknown-preset/.micold/flow/flow.toml
flow/tests/mistakes/unknown-preset/expected.txt
flow/tests/mistakes/variable-name/.micold/flow/flow.toml
flow/tests/mistakes/variable-name/.micold/flow/steps/mine/step.toml
flow/tests/mistakes/variable-name/expected.txt
flow/tests/mistakes/version/.micold/flow/flow.toml
flow/tests/mistakes/version/expected.txt
flow/tests/mistakes/worker-replaces/.micold/flow/flow.toml
flow/tests/mistakes/worker-replaces/expected.txt
```
