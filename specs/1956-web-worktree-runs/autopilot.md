# Autopilot ledger — #1956 web-worktree-runs

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1956 (feat: web client sandbox status, session history and parallel runs; narrowed in spec). labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no <!-- `yes` when the run started with AUTOPILOT_SUPERVISED set: an escalation is recorded and the turn ends, no interactive question -->
- **Issue**: #1956
- **Worktree branch**: feat/1956_triage-web-pr-jira-usage
- **Started**: 2026-12-08
- **Phase**: milestone M1 reviewed, full gate and PR next
- **Next step**: M1 full gate, push, open PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2291 | Design | MERGED | 7e4a7ad8dd0cd67dd76cfa0c33c4e36357f5da56 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | Runs screen at `?runs=` (two groups, details, open) | #… | CLEAN (3 MINOR, fixed prose only; US3 before US2 because the count is the only entry point) |
| M2 | T016–T025 | full | Parallel-count badge on card and row opens the screen | #… | pending |
| M3 | T026–T031 | light | End a run from the screen | #… | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review A spec | 1 | spec | 23d03f0cc | 735b59b21f5d7872508840025b5062dbdfd2597c:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 3 MAJOR, 2 MINOR; all fixed in spec (scope restated vs Overview card, browser parity and race edge cases, FR-007 badge-only navigation); not re-reviewed, requirement wording only |
| Review plan | 1 | plan artifacts | n/a (previous part, not recorded) | n/a | CHANGES: 3 MAJOR, 3 MINOR; all fixed before commit |
| Review plan | 2 | plan artifacts (full, snapshot of round 1 missing) | 1ccdd813b | 8e7ad9f7a7b9c06621248b2ea720aed4eb2a76d6:1ccdd813b615fce86cf8b9ea43afbf3aa872a506 | CLEAN (3 MINOR, fixed prose only) |
| Review plan | 2 | plan artifacts | 84dd2be46818402567eef289e802fc81681007d8 | 8e7ad9f7a7b9c06621248b2ea720aed4eb2a76d6:1ccdd813b615fce86cf8b9ea43afbf3aa872a506 | CLEAN |
| Review tasks | 1 | tasks, milestones, checklist | 90331611a | 1a11d3ed2ddc277ccf08374b99d60e973dcd3f21:90331611a9b907592852c6c3ba9529b313157a20 | pending |
| Review tasks | 1 | tasks, milestones, checklist | d15f3a0fe9ef641924527c1848d3d878d6decf20 | 1a11d3ed2ddc277ccf08374b99d60e973dcd3f21:90331611a9b907592852c6c3ba9529b313157a20 | CLEAN |
| Review tasks | 2 | 2291 | 75c5b7e321c95e76b0d85c4f01b5220a810ccc67 | 9d9d51862a1f8c696adfbba58a927ad7615b4020:75c5b7e321c95e76b0d85c4f01b5220a810ccc67 | CLEAN |
| Review tasks | 3 | 2291 | 34d914b8bcf18c02e94ee798d858283d17510f4d | b9ec2fb6332a48a8cd1eca4a1110aeb50d75f6d1:34d914b8bcf18c02e94ee798d858283d17510f4d | CLEAN |
| Review A M1 | 1 | code-review high | SNAP | 48da64dd54f532b1e285e1c20af9d9c5819bba91:203b9f7a658ece260c36aef93973002232b8e936 | 1 important fixed (AppShell home link ignored ?runs=, test added), 2 important/nit declined, 4 nits declined |
| Review B M1 | 1 | conformance | SNAP | 48da64dd54f532b1e285e1c20af9d9c5819bba91:203b9f7a658ece260c36aef93973002232b8e936 | CLEAN (3 MINOR: no tdd log; plan-drift.sh lacks ts/tsx so reports all UNPLANNED, no real drift; openRuns decision recorded) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | A | RunsView group header counts unavailable runs | The header counts the rows listed in the group (what the user sees); the badge counts available ones by design (FR badge rule) |
| M1 | A | unavailable run grouped under Running; RunRow not focusable; parallelCount unused; runs.end/badge.open keys early; multi-key URL precedence | Nits; spec lists unavailable rows in their state group with an Unavailable tag; parallelCount and the keys are consumed by M2/M3 tasks; URL precedence matches existing session/changes behaviour |

## Handover

None.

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

- Sandbox status in the web client: the daemon exposes no sandbox state; needs a daemon contract first (own issue).
- Provider-store session history: only reachable via the MCP tool list_resumable_sessions; needs a daemon wire message (own issue).

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>

- client-e2e cannot run on this host: Playwright browsers fail to launch (missing libglib-2.0.so.0 etc., no root); left to CI. tests/settings/daemons.test.tsx passed 3 of 3 alone on the branch; it is an existing timing flake under full-suite load (untouched by this milestone).
