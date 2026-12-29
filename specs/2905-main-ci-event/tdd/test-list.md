---
feature: 2905-main-ci-event
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 22
suite_baseline: unknown
---

# Test List: the coordinator is told when CI on main fails

The behaviors are those that `tasks.md` names in each test task; this list says where they are and how far they are.

| id | behavior | task | state | test |
|----|----------|------|-------|------|
| A1 | A failed run of main puts one `main_ci_failed` with run, commit and jobs in the inbox (US1) | T012 | DONE | `crates/micold-orchestrator/tests/main_ci.rs` |
| A2 | The same failure, read again or run again, is told once (US2) | T016 | DONE | the same |
| A3 | A newer run that passes puts one `main_ci_recovered` there (US3) | T019 | DONE | the same |
| U1 | State, requests and events are stored, together or not at all | T002 | DONE | `tests/orchestrator/main_ci.rs` |
| U2 | The fake GitHub answers scripted runs | T006 | DONE | `fake_github_runs.rs`, `fake_github.rs` tests |
| U3 | What is requested, which runs and jobs count, the failure event | T007 | DONE | `core/main_ci.rs` tests |
| U4 | One cycle: who is told, tokens, reasons of failure | T009 | DONE | `tests/orchestrator/main_ci.rs` |
| U5 | At most 300 requests an hour, over a restart too | T010 | DONE | the same |
| U6 | The *Transitions* table: told jobs, new jobs, two coordinators, what is dropped | T014 | DONE | `core/main_ci.rs` tests |
| U7 | A restart, an outage, a lost pointer | T015 | DONE | `tests/orchestrator/main_ci.rs` |
| U8 | The recovery event | T018 | DONE | `core/main_ci.rs` tests |
| U9 | Cancelled runs: told by their jobs, read once, within the budget | T023, T025 | DONE | `core/main_ci.rs` tests, `tests/orchestrator/main_ci.rs` |
