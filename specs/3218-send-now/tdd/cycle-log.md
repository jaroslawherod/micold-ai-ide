# Cycle log: "Send now" (#3218)

There is no `test-list.md`: the tasks name their tests. One entry per test task.

- **T001/T002** red: `cargo test -p micold-core --lib sessions::structured::receipt` with a stub: `left: None right: Some(Receipt { … state: Queued })`; `user_message`: 3 failed, the line had no `uuid`. The golden line was written by hand before the code and not seen red apart: the filter named no target. Green: 299 of the core's structured, client_api and work_order unit tests.
- **T003/T004** red: `cargo test -p micold-core --test main`: `cannot find HandOverTime in messages`, `no variant named SendNow found for enum ClientMsg`, `QueuedSummary has no field named unsure` (types only, so the red is a compile error). Green: the whole target, 1900 passed; `tsc --noEmit` in packages/protocol and apps/client is clean; micold-daemon structured_input 26 and structured_input_saved 7 passed.
- **T005/T006**, with the `input.rs` and `turn.rs` part of T013 to T015, T017 and T018: red: `cargo test -p micold-core --lib sessions::structured::input`: `unresolved import input::Outgoing` (a compile error; the tests were never seen to fail on behaviour, all passed at the first run that compiled). Green: 150 of `sessions::structured`; the target's structured_input 30 passed with only its `pump` calls moved to `step`.
