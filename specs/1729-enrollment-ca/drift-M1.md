# Drift of M1 (accepted)

Paths the plan-drift check lists as unplanned or missing, each with its reason.

- contracts/ca.md, contracts/enroll-http.md: not missing; the script resolves them from the repo root, they live in `specs/1729-enrollment-ca/contracts/`
- Cargo.lock, crates/micold-daemon/src/lib.rs, crates/micold-daemon/src/main.rs: T001/T016 dependency and module/subcommand wiring
- crates/micold-core/src/daemon_config/{mod,resolved,validate,tests}.rs: T005/T017 the `[orchestrator]` enrollment keys and their validation, named by directory in tasks.md
- crates/micold-daemon/migrations/{sqlite,postgres}/0003_enrollment_ca.sql: T008 schema (the migration is a `.sql` file, which the script does not read)
- docs/user-guide/orchestrator-mode.md: T019 flag documentation
- test fixtures, support files and store test modules under crates/micold-daemon/tests: T006/T014 test-side files of the planned tests
