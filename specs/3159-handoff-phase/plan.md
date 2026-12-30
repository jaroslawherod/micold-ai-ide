# Plan: HANDOFF phase

## Design

- **Core** (`coordination/board.rs`): `Phase::Handoff`; `MoveCause::WorkLeft` (a return) and `HandedOff` (ending). `observe` turns "all merged"
  into a move that `absorb` applies at once (no limit, so no `settle` wait). `PrEvidence::handed` marks the merged pull requests so a task
  returned for work left does not bounce back.
- **Storage**: migration `0051_handoff.sql` (SQLite, Postgres): `queue_tasks.handoff TEXT` (JSON). The hand-off row of #3060 (`task_hand_offs`)
  begins on the move to HANDOFF.
- **Driver**: `hand_offs` alone brings back and prompts the worker; the board's session look skips tasks in HANDOFF.
- **Report**: `report_hand_off` validates, stores the report and moves the task in one board change, then ends or removes the row.
- **Surfaces**: `TaskPhase::Handoff`, `TaskQueueRow.handoff`, generated TypeScript, mock, web board column, MCP description, prompts, docs.

## Constraints

Constitution gates: none affected beyond the usual (TDD for core rules, no new dependency). UI changes use existing board primitives only.
