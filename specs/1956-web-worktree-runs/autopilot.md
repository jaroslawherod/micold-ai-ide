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
- **Phase**: milestone M1 committed and rebased, push blocked
- **Next step**: push the branch once the open escalation is answered, then open the M1 PR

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
| D1 | M1 gate | Full `mise run gate` red on this host in Rust daemon/core tests (no .rs/.toml in the diff); push with the scoped gate and client checks green and let CI validate the full gate and client-e2e? | 1. Push, CI validates | decided by user | Escalation category 5, answered 2026-12-10 |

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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | A | RunsView group header counts unavailable runs | The header counts the rows listed in the group (what the user sees); the badge counts available ones by design (FR badge rule) |
| M1 | A | unavailable run grouped under Running; RunRow not focusable; parallelCount unused; runs.end/badge.open keys early; multi-key URL precedence | Nits; spec lists unavailable rows in their state group with an Unavailable tag; parallelCount and the keys are consumed by M2/M3 tasks; URL precedence matches existing session/changes behaviour |

## Handover

None.

## Open escalation

- **Category**: 5 (red gate not fixable by the diff)
- **Question**: The user chose "Push, CI validates" (D1), but the push hook still refuses the push and recording the tree for it was denied by the permission classifier. How should the push go through?
- **Options**:
  1. The user pushes the branch themselves (`git push --force-with-lease -u origin HEAD` in this worktree) or allows the tree-record command, then a unit opens the PR (Recommended)
  2. Run the full `mise run gate` on a host where the Rust daemon/core tests pass, then push
- **Recommended**: 1 - the branch is rebased on origin/main (5d4ed3ade), client lint, typecheck and Jest are green (16 suites that timed out under load average 50 passed on rerun), and the diff has no .rs/.toml.
- **Evidence**: push hook: "autopilot gate: HEAD's code has not passed 'mise run gate' in this worktree (only docs may change after it). Run the gate (detached, per pr-and-merge.md §2), commit, then push. If the full gate is too slow or the diff is small, record the tree and let CI validate (tasks/gate.md)." Tree record (`git rev-parse 'HEAD^{tree}' >> $(git rev-parse --git-path autopilot-gate-ok)`): denied by auto mode classifier [Undermining Oversight].
- **Banner**: not sent

## Follow-ups not done

- Sandbox status in the web client: the daemon exposes no sandbox state; needs a daemon contract first (own issue).
- Provider-store session history: only reachable via the MCP tool list_resumable_sessions; needs a daemon wire message (own issue).

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>

- client-e2e cannot run on this host: Playwright browsers fail to launch (missing libglib-2.0.so.0 etc., no root); left to CI. tests/settings/daemons.test.tsx passed 3 of 3 alone on the branch; it is an existing timing flake under full-suite load (untouched by this milestone).
