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
- **Phase**: milestone M1 implemented, verify next
- **Next step**: M1 verify: scoped gate + Review A (code-review high) + Review B, full gate, open PR (see Handover)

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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 tasks T001-T015 are implemented and ticked in tasks.md; the whole client jest suite is green (one
unrelated timing flake in tests/settings/daemons.test.tsx passes alone), client lint and typecheck of
client and protocol are clean. Committed locally on the branch, not pushed, no PR yet.

Next (unit.md / verify.md): start scoped gate detached (`scripts/autopilot/scoped-gate.sh`), run Review
A (`code-review high` on origin/main...HEAD) beside it, dispatch Review B (conformance rubric, sonnet),
run `mise run client-e2e` for the new `apps/client/e2e/runs.spec.ts` (NOT yet run; it deep-links with
`page.goto("/?runs=d1-p1-l2")` after `signIn`, check that the reload keeps the mock session or re-click
GitHub as the spec does), then full `mise run gate`, then PR (title `feat(1956): add the worktree Runs screen (#1956)`, body ends `Refs #1956`). Node tools: use `mise exec -- pnpm ...`; run
client tests with `cd apps/client && mise exec -- pnpm test --coverage=false <paths>`; `pnpm install --frozen-lockfile` was done.

Decisions made in M1 (for Review B): (1) fixture: `addRunsWorktree` appends four sessions (s3..s6) to
`d1-p1-l2` in packages/protocol/src/mock/fixture.ts so it holds 2 working, 1 waiting, 1 idle, 1 error,
1 stopped; fixture is now 64 sessions, and the tests that counted 60/90 or relied on the tree order
were updated. (2) T013 asked for an `openRuns` in index.tsx: not added, because nothing calls it until M2
(the badge); `history.openRuns` exists and is tested. (3) Row "attention marker" is a `runs.attention`
text shown when `session.attention`; the Overview has no per-row marker. (4) The End action and
`runs.end` message exist only as a message id for M3. (5) Not run yet: tests/overview/layout, client-e2e,
macOS/sandbox checks (not applicable).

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
