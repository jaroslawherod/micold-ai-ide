# What the flow costs: checks, model, effort

Read with [choose.md](choose.md) at entry, and by a unit at its start and before its PR.

The choice decides the checks, the model and the effort; there is no second class scheme. Each flow's
file has a *Requires* table. In short:

| Flow | Tests | TDD artifacts | Review rounds | Other |
|---|---|---|---|---|
| chore, docs-only | none | none | none | the completeness check |
| chore, CI or scripts | the changed scripts' suites | none | A at `low` | |
| bug | a regression test | none | A at `medium` | |
| bugfix | regression test, spec patch | `speckit-bugfix-verify` | spec patch, A at `medium` | |
| feature | the full chain | yes | spec, plan, tasks, A and B | `speckit-tdd-verify` |
| plan | none: no code | none | the plan review, round 1 opus | `plan-tasks.sh` dry run, then apply |

**Docs-only** means every changed path is a doc: `docs/`, `*.md`, `specs/` (spec, plan, tasks and
other Spec Kit artifacts), `.claude/skills/`, `.claude/agents/`, and ledgers (autopilot
ledgers, `tasks/` notes). It is a chore. It needs no test, no TDD artifact and no prose
review: only `scripts/checks/check-doc-set-complete.sh origin/main HEAD`, which fails when a file a touched
spec directory, skill or agent requires is gone. It never judges wording. A path in that set that
can change behaviour (a file a script parses, a spec file a test reads) is not docs-only: the
`.gitattributes` `-micold-docs` exceptions name them. Name any other such path in the ledger and
run the one suite that reads it.

## Model and effort

The flow and level choose the session model, the model's effort and the subagents' models. The table
is the starting point; refine it from measured cost and quality.

| Flow, level | Session model | Model effort | Subagents |
|---|---|---|---|
| chore, docs-only or `effort:low` | sonnet | low | sonnet; `Explore` and workers may use haiku |
| chore, CI or scripts | sonnet | medium | sonnet |
| bug | sonnet | medium | unit and reviewers sonnet |
| bugfix | opus | medium | bugfix unit opus (`effort:low` or a known fix: sonnet); milestone unit and reviewers sonnet |
| feature, `effort:high` | opus | high | spec, clarify and plan units and first-round artifact reviews opus; tasks, milestone and close units, code reviews and re-reviews sonnet |
| plan | opus | high | plan unit and its review round 1 opus, re-review sonnet; task creation on a sonnet unit at low effort |

- **Opus is for planning, implementation runs on Sonnet**, whatever the session model: every dispatch
  passes the flow file's model ([dispatch](../tasks/dispatch.md)).
- **Haiku is never a session or a unit model.** Only an agent inside a unit (`Explore`, a worker)
  may run on it.
- A parent session sets the session `model` and `effort` in `create_session` from the labels, and passes the
  same choice in the orchestrator block: a session's model cannot change without re-writing its
  context. The unit applies the row to the subagents it dispatches (the Agent tool's `model`).
- Work that needs more (a flow switch) returns `NEXT:`. A heavier model applies at once to new
  subagents, and to the session only through a fresh session.
- Record flow, model and effort in the ledger's `flow`, `effort` and `model` fields. Each
  flow file's phase table (`Executes`, model, effort per phase) refines this table: [phases](../rules/phases.md).

## Check the flow

The unit writes the flow, model and effort in its ledger (`flow`, `effort`, `model`), says
whether it confirmed or overrode the parent's `flow:*`, and before the PR checks the flow against the
real diff (`git diff --name-only origin/main...HEAD`): a chore that changed behaviour, or a docs task
that touched code or a path a script or test reads, is the wrong flow ([switch.md](switch.md)).
