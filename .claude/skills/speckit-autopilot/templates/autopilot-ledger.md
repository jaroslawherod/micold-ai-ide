# Autopilot ledger — #<issue> <slug> [BUG-<issue>]

A YAML form of this ledger is `scripts/autopilot/schema.sh new ledger` ([formats](../schemas/formats.md)); this Markdown form stays readable for runs in flight.

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: <the user's original prompt, verbatim; then `labels: <those read at entry>`>
- **Kind**: bug | bugfix | feature | chore | plan
- **Effort**: high | low | default
- **Model**: <session model>, effort <low|medium|high>; subagents <model>; flow <confirmed|overridden from the bot's `flow:*`>; checked against the diff <yes, date> <!-- choose.md, Model and effort -->
- **Supervised**: yes | no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #<n>
- **Worktree branch**: <exactly `git branch --show-current`>
- **Started**: <YYYY-MM-DD>
- **Phase**: <the unit at work: spec, clarify, plan, tasks, milestones, close, bug, bugfix, chore> | done (set in the run's last PR)
- **Next step**: <the one concrete action a resumed session takes first>

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #… | Design | open / merged | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T018 | full | … | #… | pending / in-progress / in-review / ci / merged |

## Tasks

One row per task in tasks.md (bug, chore: one row `C`/`B`). Written before the task starts, kept
true while it runs ([rules/phases.md](../rules/phases.md)). Gate cells hold `<gate>: <result or reason>`
entries split by `;`. `handoff-check.sh` fails on a task not `done` or without a gate entry.

| Task | Assignee (unit, session) | Model, effort | Executes | State | PR | Gates run | Gates excluded |
|---|---|---|---|---|---|---|---|
| T001 | M1 unit, <session id> | sonnet, medium | unit | queued / running / done | #… | scoped-gate: green at <sha> | e2e: on demand only (#2475) |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Review B M1 | 1 | M1 | <git rev-parse HEAD, 40 hex> | <review-snapshot.sh tree:head> | CHANGES: 2 MAJOR |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

None. <or, one question:>

```
- **Category**: <number and name from rules/escalation.md>
- **Question**: <one sentence>
- **Options**:
  1. <label> (Recommended) — <description>
  2. <label> — <description>
- **Recommended**: <label> — <reason>
- **Evidence**: <paths, commands, results>
- **Banner**: sent <date>
```

<A batch: `### Q1`, `### Q2`... each holding Question, Options, Recommended and Evidence; Category and
Banner stay above them. `scripts/autopilot/run-status.sh` reads these fields.>

## Tokens

<Written by `scripts/autopilot-tokens.py --ledger <ledger> --phase <unit>` at each phase end,
append-only; never edit by hand. Columns: Phase, Kind (unit|total|model), Unit, Model, Effort,
Executes (self|unit), Input, Cache read, Cache write, Output, Cost eq, Wall s, Tool calls,
Rebuilds, Review rounds. `scripts/autopilot/token-report.sh` sums the `unit` rows.>

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
