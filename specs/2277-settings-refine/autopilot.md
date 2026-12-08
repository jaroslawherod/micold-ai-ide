# Autopilot ledger — #2277 settings-refine

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: "refine settings. Add more per project settings like default prompt, mcp servers tokens . Right now it looks like it's a bit out of sync there are projects that I've removed but there is no project that I've added recently. Make it more usefull - improve user experience on how to see when sections starts when ends use material cards, make settings full screen" labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #2277
- **Worktree branch**: claude/project-thread-dshhmq
- **Started**: 2026-12-08
- **Phase**: spec
- **Next step**: round-2 spec review (orchestrator, sonnet), then clarify unit (2 NEEDS CLARIFICATION markers in spec.md)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #… | Design | open / merged | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T018 | full | … | #… | pending / in-progress / in-review / ci / merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec review | 1 | spec.md | (uncommitted at review) | 0cc36daead0ff96f92192905604b47664598a884:9d36b2f19521568490ff5ff283c4c9bfea48da0d | CHANGES (run in orchestrator): F1 MAJOR browser-differences edge case, fixed; F2 MINOR SC-004 checkable, fixed; F3 MINOR story 5 last milestone, fixed. Prose-only fixes except F1 (adds test-scope claim): orchestrator runs round 2 |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Root cause (sync bug)

Settings lists the orchestrator project registry (`project_registry`), not the sidebar's daemon projects. `AddProject`, `AddProjectUrl`, `ForgetProject` in `crates/micold-daemon/src/orchestrator/ws.rs` never touch it; rows come only from `migrate_daemon.rs`, manual add by identity, token mapping. `OrchestratorProjects.tsx` loads once (reloads only on token change). Spec FR-001..FR-007.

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

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
