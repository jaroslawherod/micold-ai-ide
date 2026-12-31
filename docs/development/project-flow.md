# The flows of this repository

How a task of this repository is worked, and where each part is. For what a project's flow is and how to write one, see
[Project flows](../user-guide/project-flows.md).

## Where each part is

| Part | Where |
|---|---|
| The framework: the program that runs a flow, the presets `light` and `spec-kit`, their steps and review rubrics | `flow/` |
| This repository's own steps | `scripts/tests/fixtures/micold-flow/`, which becomes `.micold/flow/` with the switch below |
| Today's skill, for runs without the board | `.claude/skills/speckit-autopilot/` and `scripts/autopilot/` |

A change that another project would want too belongs in `flow/`. Only what holds here alone belongs in this repository's
own steps.

## This repository's own steps

| Action | Step | What it does |
|---|---|---|
| `check` | `scoped-gate` | `scripts/autopilot/scoped-gate.sh`: format, then clippy and tests of the changed crates |
| `check` | `docs-check` | For a change of documentation or skills: every file a touched set requires is there |
| `review` | `visual-review` | For a change of how the client looks: the [UI design rules](ui-design-rules.md) |
| `on-red` | `ci-triage` | The verdict of `scripts/ci/ci-triage.sh` on the failed checks, for the preset's next step |
| `open-pr` | `title-rules` | The prefix and the issue number of a pull request title |

A step of kind `command` ends with 0 (passed), 1 (did not pass) or anything else (could not run, which stops the flow),
so each one has a `run.sh` that maps what its script ends with. `scripts/tests/flow-own.test.sh` holds that, and runs
`micold-flow check` of the same commit on the folder. CI selects it for a change under `flow/` or of the folder.

The switch, a `.micold/flow/` that states `preset = "spec-kit"`, is a pull request of its own. It waits for a release
that has the preset, on the install that queues this repository's tasks. Until then the repository has no flow of its
own on the board, and its workers read `.micold/prompts/worker.md`.

## Today's skill, until M4

Runs without the board (cloud threads, and local runs of `/speckit-autopilot`) work by today's skill until milestone M4
of issue #3059. What the preset took over is not copied there:

- The six review rubrics are relative links in `.claude/skills/speckit-autopilot/rubrics/` to the `rubric.md` of the
  preset's review steps. Change the rubric in `flow/`; both kinds of runs read it. A point that holds in this repository
  alone goes into `rubrics/micold.md`.
- `.claude/skills/speckit-autopilot/moved.toml` lists each file of the skill, of `scripts/autopilot/` and of the
  issue-writing skill, with what became of it. A new file there needs an entry.
- `scripts/tests/autopilot-moved.test.sh` holds the list to the files, and refuses a passage of `flow/` that stands a
  second time elsewhere. CI runs it on every pull request, in the job `docs check`.
- An epic can be planned by either kind of run and continued by the other:
  `scripts/tests/autopilot-epic-both-ways.test.sh`.

## Comparing the two

`scripts/autopilot/compare-runs.py` gives a row of tokens and review rounds for a run of the skill and for a task on the
board, in the same units. The rows of this repository are in `specs/3062-spec-kit-preset/comparison.md`.
