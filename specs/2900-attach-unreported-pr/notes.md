# #2900 working notes (resume here)

Branch `task-e2e67d1e`, PR #3073 (draft, label `full-ci`), reported with `report_pr`. Waiting for CI on `93f777549`.

User decisions: an unreported PR, draft or ready, is monitor only; the task never moves or merges without a report. Keep #3073 a draft until CI is green (tests are written). Never merge.

## Done
- T001-T020, review fixes, mutant tests. Spec, plan and code say monitor only.

## Left
- On a `returned` event: fix, push, `report_pr`. On conflict: merge origin/main.
- CI green: `gh pr ready 3073`, `report_pr`.
- Handoff before `report_done`: check acceptance against main, close #2900 (or tick and list what remains), remove `in-progress`, post the `Tokens:` line, file follow-ups with `autopilot-issue` (flaky Firefox `e2e/pseudo.spec.ts:158`, seen on c32b7c7b3; mutants shards hit the 40 min budget after 1-2 mutants if still so).

## Local builds
Memory is 2-4 GiB: one cargo job, no debuginfo, one build at a time, no subagent meanwhile; check `/sys/fs/cgroup/memory.max` and kill your own build before the limit. In a test orchestrator the clock stands still and structured turns need `spawn_input_driver`.
