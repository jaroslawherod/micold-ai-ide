---
feature: 2904-dead-worker-slot
loop: inside-out
profile: .specify/memory/tdd-profile.md
---

# Test List: a dead worker frees its slot

The test tasks of [tasks.md](../tasks.md) are the list: each names its behaviors, their file and the scenario or requirement they
prove. One batch per test task, not one cycle per behavior. State of a batch: [cycle-log.md](cycle-log.md).

| Batch | Tasks | Level | Traces |
|---|---|---|---|
| B1 | T001, T002 | core unit | FR-004, FR-005 |
| B2 | T003, T004 | store | FR-002, R10 |
| B3 | T005 to T007, T012, T013 | core unit and random runs | FR-001 to FR-005, FR-018, SC-004, SC-005 |
| B4 | T008, T009, T014 | orchestrator on a set clock | US1, FR-007, FR-018 |
| B5 | T010, T015 | client API and tools | FR-006 |
| B6 | T011, T016 | client | FR-006, FR-016 |
| B7 | T019, T020, T025 | core unit and random runs | FR-009, FR-011, SC-002 |
| B8 | T021, T022, T026 to T028 | orchestrator on a set clock | US2 |
| B9 | T024 | end to end, real daemon | US2, SC-002 |
| B10 | T023, T030, T032, T033 | client and browser | US3 |
| B11 | T031 | orchestrator | US3, FR-014, FR-015 |
