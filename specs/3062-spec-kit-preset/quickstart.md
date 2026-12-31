# Quickstart: check that it works

Commands with `mise run`, or `scripts/dev/build-lock.sh cargo` in a cloud thread.

## A. Automatic

| What | Command | Expected |
|---|---|---|
| Framework, presets, helpers | `scripts/tests/flow.test.sh` | green |
| View and rule | `cargo test -p micold-core task_steps` | green |
| Bug, bugfix, chore; feature; epic | `cargo test -p micold-orchestrator --test orchestrator flow_named` (`flow_feature`, `flow_epic`) | each flow from its label to its end |
| With the web client | `mise run client-e2e-real` | green, also as the job `client e2e real` |
| Card, dialog, settings | `pnpm --filter @micold/client exec playwright test named-flow task-steps project-flow` | green on three engines |
| The move | `scripts/tests/autopilot-moved.test.sh`, and the suites `scripts/tests/autopilot*.test.sh` | green |

## B. Another project

In an empty Git repository: install Spec Kit with its two extensions as the guide says, write

```toml
framework = 1
preset = "spec-kit"
```

to `.micold/flow/flow.toml`, and run the released `micold-flow check` and `micold-flow show --flow bug`. Remove `.claude/skills/speckit-plan`: the check names it.

## C. On the owner's stack, after PR 2

1. The install runs a release with the preset. Queue a bug of this repository. Its card names the flow; it ends in a merged pull request and a closed issue whose comment has the line `Tokens:`.
2. The same with a feature: a design task, then its milestones one after the other.
3. Run one bug or chore in a cloud thread.
4. Put the rows into `comparison.md`.
