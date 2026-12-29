# Plan: HANDOFF phase

## Design

- **Core** (`coordination/board.rs`): `Phase::Handoff`; `MoveCause::WorkLeft` (a return) and `HandedOff` (ending). `observe` turns "all merged"
  into a move that `absorb` applies at once (no limit, so no `settle` wait; the pod is brought back by the existing `wants_session` ask).
  `PrEvidence::handed` marks the merged pull requests so a task returned for work left does not bounce back. `Facts::handoff` is the report
  given in the current phase.
- **Storage**: migration `0048_handoff.sql` (SQLite, Postgres): `queue_tasks.handoff TEXT` (JSON).
- **Report**: `report_done.handoff` is validated and stored on the task in the same board change; the `done` message body gets a summary.
- **Runtime**: `handoff` inbox event on entry; approvals of an item that enters HANDOFF are carried out, not voided; the merge gate and session
  service still close and stop only DONE items.
- **Surfaces**: `TaskPhase::Handoff`, `TaskQueueRow.handoff`, generated TypeScript, mock, web board column, MCP descriptions, prompts, docs.

## Constraints

Constitution gates: none affected beyond the usual (TDD for core rules, no new dependency). UI changes use existing board primitives only.
