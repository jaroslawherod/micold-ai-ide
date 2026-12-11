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
- **Phase**: design-pr
- **Next step**: orchestrator: wait on CI and merge the design PR; then milestone M1

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2358 | Design | open | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T014 | full | Metrics on the ops listener | — | pending |
| M2 | T015–T025 | full | Per-session request limit (rate_limited) | — | pending |
| M3 | T026–T037 | full | Upgrade limit (4429) and link bandwidth cap | — | pending |
| M4 | T038–T050 | full | Graceful shutdown on SIGTERM | — | pending |

US2 split along its scenarios (2.1–2.4/2.6 vs 2.5/2.7): ~23 tasks. US3 kept whole (13 tasks): its scenarios share one drain sequence and the client/daemon reconnect handling must ship with the 1012 notice. Polish T051 (quickstart §B, no code) is left to the close unit.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | Over-limit client on request-rate limits: delay, refuse, or per request kind? | Refuse with a reason the client can show; never delay (FR-004, US2.1) | user | AskUserQuestion 2026-12-10 |
| D2 | clarify | Bandwidth cap: both directions together or each separately? | Each direction separately; one configured value applies to each (FR-005, US2.7, SC-005) | user | AskUserQuestion 2026-12-10 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec | n/a | 301ae8522309733acbc95c16adbad89bdb4b6101:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 4 MAJOR (fixed) |
| Spec | 2 | fix diff | n/a | 9e4eafc9cfebda0bb33c7ab234c60433d51c4e04:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CLEAN (1 MINOR, fixed prose only) |
| Spec | 2 | spec | 2f70e5cb8956b4746f537d285f9748e95353f75e | 9e4eafc9cfebda0bb33c7ab234c60433d51c4e04:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CLEAN |
| Plan | 1 | plan | n/a | b736a099def214fc80f556d40afc4a677cc3e390:efdbe3bace1605f4a0bd3f2aabad2a8ee51361d3 | CHANGES: 2 MAJOR (outbound cap placement vs slow-consumer; terminal frames vs request budget), 3 MINOR — all fixed |
| Plan | 2 | fix diff | n/a | 7eb0e2152966011c62efac03de982f036aeb5def:e24912c0ab431e9ee7dcc551aa71794cb38657cd | CHANGES: 1 MAJOR (outbound pacing missed sync Conversation::send / terminal relay; fixed: charge in sync to_daemon, wait only in client readers), 1 MINOR fixed |
| Plan | 3 | fix diff | 3c71e7a50bb63869acf2d4f2acc785ae29f1d2fd | 5a66ad7ed68d48f858a7062c298f21e92bbec1f2:ee85b23aa0eb50160f05a581b905e3b118abe6af | CLEAN (1 MINOR, fixed prose only) |
| Tasks | 1 | tasks | n/a | cc0b7cfe7e5b7d73b9624a6a8d820b948779ccf6:f7b75608ae52e6dad70bc41e98b973bc191f0a48 | CHANGES: 2 MAJOR (e2e Verify needs e2e-kind; M3 Verify two cargo filters), 3 MINOR — all fixed |
| Tasks | 2 | fix diff | 28e5376b74fb50563a3f1d7e5c2900216f78da77 | dfbdc95ff88a479b16c98fce28d84f5ad2e43df4:aaa0e1e14ddaf28b3555be0193c77e0a4e3da586 | CLEAN (1 MINOR, fixed prose only) |
| Tasks | 2 | 2358 | 28e5376b74fb50563a3f1d7e5c2900216f78da77 | dfbdc95ff88a479b16c98fce28d84f5ad2e43df4:aaa0e1e14ddaf28b3555be0193c77e0a4e3da586 | CLEAN: design PR verdict; spec, plan and tasks reviews all ended CLEAN, tasks round 2 covered the final artifacts, head differs only in ledger since |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

None.

## Follow-ups not done

- speckit-analyze F6: plan.md now states unix-socket links get the socket close as their reconnect notice (no 1012); spec unchanged.

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
