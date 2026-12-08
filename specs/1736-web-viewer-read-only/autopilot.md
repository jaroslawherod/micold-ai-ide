# Autopilot ledger — #1736 web-viewer-read-only

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1736 "feat: web client — transcript read-only for viewers (hide composer and actions)" (triaged 2026-12-07; remaining scope: viewer sees no composer or changing action). labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #1736
- **Worktree branch**: feat/1736_triage-web-live-transcript
- **Started**: 2026-12-08
- **Phase**: spec
- **Next step**: clarify unit: spec has no open markers; confirm FR-006 (report_view exempt) and fail-closed role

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
| D1 | spec | Viewer may watch terminal/setup? | No, refused; follow-up | agent-resolved | spec.md Assumptions |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec | - | de564ce4:b7a7f81b | CHANGES: 1 BLOCKER 2 MAJOR, fixed |
| Spec | 2 | fix diff | - | a9f9f1e9:b7a7f81b | CHANGES: 1 MAJOR (dismiss_env_notice), fixed; 2 MINOR wording, fixed prose only |
| Spec | 2 | spec | ed2889cebabaa716b639e25bb5b24971320c3b43 | cdaaa1c2f24ea03c738593d0555da8ab69718f39:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CLEAN |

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

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
