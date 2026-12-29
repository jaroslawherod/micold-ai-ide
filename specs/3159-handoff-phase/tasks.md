# Tasks: HANDOFF phase

- [X] T001 Core: failing tests for FR-002, FR-005 to FR-008 (`board/handoff.rs`)
- [X] T002 Core: phase, causes, evidence, report type, `observe`/`absorb`/`ending`/`wants_session`
- [X] T003 Store: migration, task column, facts, `moved`, decisions, queue row
- [X] T004 `report_done`: schema, validation, storage, coordinator message; `report_pr` refused in HANDOFF
- [X] T005 Runtime messages: `handoff` event, `work_left` return, resume text
- [X] T006 Protocol types, mock, web board
- [X] T007 Prompts, run-flow skill, MCP descriptions, autopilot handoff task, user guide
- [X] T008 Orchestrator and end-to-end tests

## State (2026-12-29)

- Done: T001 to T008. PR #3163 is open and reported with `report_pr`; issue #3159. Task id 0c12b031-fb35-40cc-a967-6f3a9aa07647.
- Left: wait for CI on #3163 and fix what fails (no Rust test was run locally; the pod runs out of memory linking tests, so only
  `cargo check`/`clippy` one crate at a time with `CARGO_BUILD_JOBS=1`, `CARGO_PROFILE_{DEV,TEST}_DEBUG=0`, through `mise exec --`).
  Most likely to fail: pod tests (`worker_pods/done.rs`, `flow_worker.rs`) and e2e `workers/{rows,flow}.rs`.
- After the merge: the handoff (verify #3159 on main, close it, Tokens line, `report_done`).
- Note for the report: the web mock still goes from a merge straight to done; #3155 stays separate.
