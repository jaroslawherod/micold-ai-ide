# Autopilot ledger — #2232 web-client-followups

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: jaro (2026-12-07): "do web client follow ups" (issue #2232; labels: enhancement, flow:feature, effort:low, in-progress)
- **Kind**: feature
- **Effort**: low
- **Supervised**: no
- **Issue**: #2232
- **Worktree branch**: claude/project-thread-sfgq18
- **Started**: 2026-12-07
- **Phase**: design-pr
- **Next step**: orchestrator opens design PR from /tmp/scratch/pr-title.txt and pr-body.md; then M1

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2233 | design (spec, plan, tasks) | merged 2026-12-07 | a601815 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T011 | full | Background subagent ends exited/error | | pending |
| M2 | T012–T021 | full | Terminal opening input, phone pick, Settings drawer | | pending |
| M3 | T022–T028 | full | Alt+N/xterm/RTL pins | | pending |
| M4 | T029–T036 | full | Test debt, #2206 SC-002 steps | | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 59d286cce5c0 | 59d286cce5c01e2bee17f9da15cab1d38d493a3f:a2265901a0101f6929868c21b5734eb189be5dc2 | CHANGES (F1,F2 MAJOR fixed; F3-F5 MINOR fixed) |
| Spec | 2 | spec.md | 8db0d96dd282d481f0ed9bdcf84bb72611c37fa6 | 8db0d96 | CLEAN (Sonnet; F1,F2 MINOR fixed) |
| Plan | 1 | plan.md, research.md, data-model.md, contracts/client-api.md, quickstart.md | 19095ae | 2eb47b48d58c69fb933e4e5bafae50d8cbe15db6:02662c7f450503681c7c52d99925faed35e350dd | CHANGES (F1 MAJOR fixed in research.md R1, plan M1; F2-F4 MINOR fixed) |
| Plan | 2 | plan.md | cf2c56f4396c90d9b4937aa138563e0547a63603 | 9978fbd7422deb3bb009234c6af901bfa4cdbd76:19095ae191b31b5a41a3167c4e0cbb2e0d78fccb | CLEAN (Sonnet; MINOR folded) |
| Tasks | 1 | tasks.md | c2c994fa504a554ab67e73770f57947d949ede9e | 95e276c169f0bded30af022bf4f21b84638036b4:cf2c56f4396c90d9b4937aa138563e0547a63603 | CHANGES (fixed in c2c994f) |
| Tasks | 2 | tasks.md | 1532583ef3dd97d539d5f800e38b4c2500af1c3a | bfd6de5ef60fbe145b0c958e7ee8d3d40fafd92d:51d42854b75792bca7f8b1cb905f43962473c06f | CLEAN (Sonnet; MINOR folded, prose only) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1-M4 | analyze | F3 (T014 pin allowed) | Plan R4 decision: if the 390 px e2e passes, FR-004 closes as a pin and is recorded; spec FR-009 covers fixes that exist |

## Handover

2026-12-07: design PR #2233 squash-merged (a601815), main merged back into claude/project-thread-sfgq18. Next: M1 (T001-T011) in a fresh thread via `/speckit-autopilot resume`. jaro approved on a card "merge each on green" for the design PR and every #2232 milestone and close PR. Cloud orchestration: autopilot-unit/autopilot-reviewer agents available; units return REVIEW-NEEDED with a prompt file in /tmp/scratch, orchestrator dispatches reviewer (Opus r1, Sonnet re-rounds) and continues with a fresh part; orchestrator opens PRs via `gh api` REST, merges via `ccr/ready_for_review` + PUT squash; check PR body starts with the attribution lines and title is `#2232: ...`.

## Open escalation

None.

## Follow-ups not done

None yet.
