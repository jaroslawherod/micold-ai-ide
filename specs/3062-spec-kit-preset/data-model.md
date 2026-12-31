# Data model: Autopilot becomes a preset

No table and no migration. All of it is JSON that exists today, with keys that a reader of before ignores, or format 2, which it refuses.

| Entity (spec) | Where | Form |
|---|---|---|
| Preset | `flow/presets/<name>.toml` | `flows`, `actions.<action>.default` (one or a list), `given_up`; [contracts/preset.md](contracts/preset.md) |
| Bundle of format 2 | `task_flows.bundle`, `TaskFlow` in `micold-core` | `flows: Vec<String>`, `given_up: BTreeMap<String, String>`, both with a default; `FORMAT` becomes 2 for a bundle and stays 1 for a context (`BUNDLE_FORMAT`, `CONTEXT_FORMAT`) |
| Named flow of a task | the journal: `flow`, `flow_why`; `StepsReport.flow`; `StepsView.flow` | one of `flows`, none before the choice |
| Review rounds | the journal: `rounds`; `StepsReport.rounds`, `StepsView.rounds` | by step `{clean, changes}`; a round is one verdict; a task's number is their sum |
| Passed work of a document | trailers of the branch's commits | step and digest; [contracts/runner.md](contracts/runner.md) |
| Milestone list | `specs/<issue>-*/tasks.md` on the default branch | today's section; state from the ticks |
| Epic's plan, list, status, seal, claim | the epic on GitHub | today's markers, and `plan:reviewed`, `epic-closing`, `epic-left`, `epic-result`; [contracts/helpers.md](contracts/helpers.md) |
| Repeat of a check | comments of the pull request | marker with check, commit and class |
| List of moved files | `.claude/skills/speckit-autopilot/moved.toml` | `[[file]]`: `path`, `kind` (`moved`, `own-step`, `boardless`, `dropped`), `now` (for `moved` and `own-step`), `reason` (for `boardless` that has a counterpart in `flow/`, and for `dropped`) |
| Comparison row | `comparison.md`, its input in `scripts/tests/fixtures/compare-runs/*.json` | run or task, flow, input, cache write, cache read, output, review rounds, source |

## States of the chosen flow

| From | Event | To |
|---|---|---|
| none | `flow <name>` in `choose-flow` | chosen |
| chosen | `choose` in Plan | none, `choosing` |
| none, `choosing` | `flow <name>` | chosen; Plan's steps begin anew |
| chosen | new visit, merge, hand-off | chosen |
| any | the journal is lost | none; `next` asks for it as today |

## A comparison row

*Input*, *cache write*, *cache read* and *output* are the four sums of `Figures` (#3141) for a board task and the `tokens` rows of a ledger or its `Tokens:` line for a run of the skill. The price-weighted figure is counted for both
by `compare-runs.py` with the one formula of `autopilot-tokens.py` (cache write as 5 minutes where the time is not known; said in the table). *Review rounds*: `rounds`, against the rows of `reviews` in a ledger. A feature adds up its tasks.
