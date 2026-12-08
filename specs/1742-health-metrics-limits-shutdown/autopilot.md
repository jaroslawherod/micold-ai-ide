# Autopilot ledger — #1742 health-metrics-limits-shutdown

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 1742: feat: health, readiness and metrics endpoints, rate limits, bandwidth caps, graceful shutdown (#1742); labels: flow:feature, effort:low
- **Kind**: feature
- **Effort**: low
- **Supervised**: no
- **Issue**: #1742
- **Worktree branch**: feat/1742_triage-health-metrics
- **Started**: 2026-12-08
- **Phase**: clarify
- **Next step**: Run the clarify unit on the 2 NEEDS CLARIFICATION markers in spec.md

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
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec | n/a | 301ae8522309733acbc95c16adbad89bdb4b6101:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 4 MAJOR (fixed) |
| Spec | 2 | fix diff | n/a | 9e4eafc9cfebda0bb33c7ab234c60433d51c4e04:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CLEAN (1 MINOR, fixed prose only) |
| Spec | 2 | spec | 2f70e5cb8956b4746f537d285f9748e95353f75e | 9e4eafc9cfebda0bb33c7ab234c60433d51c4e04:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

- **Category**: 5 Product decision (clarify)
- **Banner**: sent 2026-12-08

### Q1
- **Question**: For request-rate limits, is an over-limit client refused outright, delayed, or per request kind?
- **Options**:
  1. Refuse with a reason (Recommended) — simple, FR-004 and scenario 2.6 need a reason the client can show; delay hides the cause and holds connections open.
  2. Delay (back pressure) — no errors, but no reason shown and ties up resources.
  3. Per request kind — refuse interactive requests, delay bulk; more config.
- **Recommended**: Refuse with a reason. Bandwidth (FR-005, scenario 2.7) is already "slowed", so the two limits differ in kind.
- **Evidence**: spec.md FR-004, US2 scenarios 1, 6, 7; repo has no rate-limit constitution rule (docs/ and 1722 spec FR-029R say only "enforce").

### Q2
- **Question**: Does the per-daemon bandwidth cap count both directions together or each separately?
- **Options**:
  1. Each direction separately (Recommended) — matches FR-002 metrics per direction; a heavy download cannot starve uploads.
  2. Both together — one budget, simpler config.
- **Recommended**: Each direction separately, one configured value applied to each.
- **Evidence**: spec.md FR-002, FR-005, SC-005; 1722 spec FR-029R is silent.

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
