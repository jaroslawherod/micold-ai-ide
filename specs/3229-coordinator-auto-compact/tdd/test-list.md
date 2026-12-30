---
feature: 3229-coordinator-auto-compact
loop: outside-in
profile: .specify/memory/tdd-profile.md
planned_at: 53981092e
suite_baseline: see cycle-log.md
---

# Test List: auto-compact threshold for coordinator sessions

The test tasks of [tasks.md](../tasks.md) are the list: each names its behaviors, their file and the requirement they prove. One batch
per test task, not one cycle per behavior. State of a batch: [cycle-log.md](cycle-log.md). T017 is a guard of behavior that does not change
(`characterization`): it is proven by breaking the choice it guards once.

| Batch | Tasks | Level | Kind | Traces | State |
|---|---|---|---|---|---|
| B1 | T001, T002 | core unit | example | FR-003, FR-009, FR-011, FR-012 | DONE |
| B2 | T003, T008 | core unit | example | US1.1, FR-004, FR-005 | DONE |
| B3 | T004, T005, T009 | daemon, stand-in CLI (outer) | example | US1.1 to US1.3, FR-007 | DONE |
| B4 | T006, T009 | orchestrator and daemon, end to end (outer) | example | US1.1 | DONE |
| B5 | T007, T010 | core contract | example | US1.4, FR-013, FR-014 | DONE |
| B6 | T012, T015 | core unit | example | US2.1 to US2.4, US2.6, FR-002, FR-006, FR-010, SC-005 | DONE |
| B7 | T013, T015 | core unit | example | US2.4, FR-001, FR-006, SC-005 | DONE |
| B8 | T014, T015 | daemon, stand-in CLI (outer) | example | US2.1 to US2.3, US2.5, US2.6, FR-008, FR-010, SC-004 | DONE |
| B9 | T017 | daemon, stand-in CLI (outer) | characterization | US3.1 to US3.3, FR-001, FR-009, FR-011, SC-003 | BASELINE |

SC-001 and SC-002 have no automated test: they need the real Claude Code (T018, quickstart B).

## Out of scope

As in [spec.md](../spec.md), *Out of Scope*.

## Verification commands

```bash
scripts/dev/build-lock.sh cargo test -p micold-core auto_compact
scripts/dev/build-lock.sh cargo test -p micold-core --test main role_prompt_contract::
scripts/dev/build-lock.sh cargo test -p micold-daemon --test mcp_binding_spawn
scripts/dev/build-lock.sh cargo test -p micold-daemon --test respawn_backoff_ladder
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator -- ws_coordinator_runtime
```
