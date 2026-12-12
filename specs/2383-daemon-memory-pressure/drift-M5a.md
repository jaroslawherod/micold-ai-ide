# Plan drift, M5a

- `crates/micold-core/src/resume.rs`, `crates/micold-core/src/lib.rs`: `plan_resume` and `ResumePlan` (T028, T032); the task says "next to `session.rs`", a new module keeps the planner pure and testable.
- `crates/micold-core/src/daemon_config/mod.rs`, `crates/micold-daemon/src/settings.rs`: the config keys `daemon.auto_resume_on_restart` and `daemon.resume_max_attempts` (T033).
- `crates/micold-core/src/location_state.rs`: carries the three new `StoredSession` fields through the local-mode sessions file (T030).
- `crates/micold-daemon/src/catalog.rs`, `crates/micold-daemon/src/state.rs`, `crates/micold-daemon/src/ops.rs`: the durable `was_running`, `resume_attempts`, `lost_to_oom` setters and `DaemonState` wrappers; `ops::start_session` clears the budget on a user start (T030, T031, T033). Persistence goes through the catalog, so `session_records.rs` was not edited.
- `crates/micold-daemon/src/lib.rs`, `crates/micold-daemon/Cargo.toml`: module registration and the `auto_resume` test target (T029, T033).
- `crates/micold-daemon/tests/idle_stop.rs`, `tests/connection/version_recovery.rs`: not edited (T027 partial). Both assert the unwind and the presentation, not the sweep, and pass unchanged; the default twin is `switched_off_the_sweep_resumes_nothing_and_the_default_is_on` in `auto_resume.rs`.
- `contracts/resume.md`, `data-model.md`, `memory-last.json`: references, not files M5a edits.
- T034b: the 60 s SC-003 run was not measured on the 6 GiB host (it risks the daemon cgroup). The task stays unticked; CI or a later run on a larger host records it.
- Gate: the sweep throttles through `plan_resume` (default reserve, per-unit size and threshold, one start per pass after an `oom_kill`); the M1 memory gate is not inside `start_session_gated`, and overridden reserve or per-unit settings are not passed to the planner. A known limit, stated in the PR body.
