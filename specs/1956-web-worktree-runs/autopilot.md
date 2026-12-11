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
- **Phase**: milestone M2 implemented, review A done, review B outstanding
- **Next step**: re-dispatch review B M2 (sonnet), then gate (CI validates, D1/D2), push, open the M2 PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2291 | Design | MERGED | 7e4a7ad8dd0cd67dd76cfa0c33c4e36357f5da56 |
| #2359 | M1 | MERGED | 4de91592abddc0e2750d3cb030e5bdca33bdb5fc |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | Runs screen at `?runs=` (two groups, details, open) | #2359 | CLEAN (3 MINOR, fixed prose only; US3 before US2 because the count is the only entry point) |
| M2 | T016–T025 | full | Parallel-count badge on card and row opens the screen | #… | in progress |
| M3 | T026–T031 | light | End a run from the screen | #… | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | M1 gate | Full `mise run gate` red on this host in Rust daemon/core tests (no .rs/.toml in the diff); push with the scoped gate and client checks green and let CI validate the full gate and client-e2e? | 1. Push, CI validates | decided by user | Escalation category 5, answered 2026-12-10 |
| D2 | M1 push | The push hook refuses the push and the tree-record command was denied by the permission classifier; how should the push go through? | Allow the tree-record command | decided by user | Escalation category 5, answered 2026-12-11; orchestrator recorded the tree and pushed 7f514f6c7 |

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
| Review B M1 | 1 | conformance | b61ea9575729fd4906ad10ac29c254907d1baf01 | 20142beac154522fec103f02c0253dc8fd419a2c:b61ea9575729fd4906ad10ac29c254907d1baf01 | CLEAN (3 MINOR: no tdd log; plan-drift.sh lacks ts/tsx, all UNPLANNED, no real drift; openRuns decision recorded) |
| Review A M1 | 1 | code-review high | b61ea9575729fd4906ad10ac29c254907d1baf01 | 20142beac154522fec103f02c0253dc8fd419a2c:b61ea9575729fd4906ad10ac29c254907d1baf01 | MINOR-ONLY (1 important home-link finding fixed with a test; rest declined) |
| Review A M1 red-CI fix | 2 | 2359 | 7f7398d3cae3a04d18f477bf5fc50f9c786dd6bc | 95e312f9f3c1afa2109ff44ec3b6baaf4005445b:7f7398d3cae3a04d18f477bf5fc50f9c786dd6bc | CLEAN (scoped re-review, sonnet: e2e runs spec opens ?runs= before sign-in) |
| Review A M2 | 1 | code-review high | d3bc6d70a | 748f40ab79667250b82b87ded0d0ee10a80a9e18:f6b6b9e90ab0165c1b399e6d7c64571c795f2b86 | 2 important + 3 nits: stale card count and focus order fixed (f6b6b9e90), sidebar keyboard reach fixed in the guide; 2 nits declined |
| Review B M2 | 1 | conformance | 722adac60 | 748f40ab79667250b82b87ded0d0ee10a80a9e18:f6b6b9e90ab0165c1b399e6d7c64571c795f2b86 | pending |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | A | RunsView group header counts unavailable runs | The header counts the rows listed in the group (what the user sees); the badge counts available ones by design (FR badge rule) |
| M1 | A | unavailable run grouped under Running; RunRow not focusable; parallelCount unused; runs.end/badge.open keys early; multi-key URL precedence | Nits; spec lists unavailable rows in their state group with an Unavailable tag; parallelCount and the keys are consumed by M2/M3 tasks; URL precedence matches existing session/changes behaviour |
| M2 | A | per-render O(locations x sessions) count recompute; 24 px badge without hitSlop | Nits: dozens of sessions per plan *Scale*; a hitSlop on the sidebar row would overlap the adjacent 48 px Changes button |

## Handover

- **Done**: T016–T025 implemented and ticked (commits 5629b23e1 red tests, d3bc6d70a feat, f6b6b9e90 review A fixes, 722adac60 drift-M2.md). Review A (high) done: stale-card count, focus order and catalog text fixed; sidebar Shift+F10 claim removed from the guide; 2 nits declined (see table). `mise run client-test`: lint and typecheck green; full Jest runs hit only timeouts at load average 47–63, and every failed suite passed alone (172/172). Rust scoped gate: no crate in the diff (SCOPE none).
- **Next**: review B M2 was dispatched at 722adac60, but the unit had to hand back before it returned. Re-dispatch it (snapshot 748f40ab…:f6b6b9e90…, or take a new one). Fix any BLOCKER or MAJOR. Then record the tree in autopilot-gate-ok with CI as the full gate (owner permission, D1/D2), `git push --force-with-lease -u origin HEAD`, and open the PR `feat(1956): open the Runs screen from a worktree's parallel count (#1956)` with body `Local gate: scoped only, full gate left to CI`.
- **Open findings**: none from review A. The e2e (T025, runs.spec.ts) has not run locally; CI runs it.
- **PR**: none yet.

## Open escalation

None.

## Follow-ups not done

- Sandbox status in the web client: the daemon exposes no sandbox state; needs a daemon contract first (own issue).
- Provider-store session history: only reachable via the MCP tool list_resumable_sessions; needs a daemon wire message (own issue).

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>

- client-e2e cannot run on this host: Playwright browsers fail to launch (missing libglib-2.0.so.0 etc., no root); left to CI. tests/settings/daemons.test.tsx passed 3 of 3 alone on the branch; it is an existing timing flake under full-suite load (untouched by this milestone).
