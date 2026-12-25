# Cycle Log: Default models for coordinators and workers in Settings

## Baseline

- Commit 0be06f9. Whole-workspace counts are left to CI (the container's disk limit); the touched crates and suites run per cycle.

## Cycle 1: core resolution, request, change kind (U1 to U7)

- Red: `cargo test -p micold-core --lib default_models` did not compile: no `DefaultModels`, `or_model`,
  `ChangeKind::DefaultModels`, `Snapshot.default_models` (13 errors).
- Green: 5 lib tests and `default_models_frames_print_back_as_written` pass; `client_api` lib tests 120 passed.
- Refactor: none needed.

## Cycle 2: store, service, route, feed (U9 to U15, A6 to A8)

- Red: `cargo check -p micold-orchestrator --tests` failed: the request had no handler, no store and no
  service method. The behaviours were not seen failing one by one: the code they name did not exist.
- Green: 6 tests of `--test orchestrator` (`default_models`, `every_shipped_version`) and 2 of `--lib`
  pass, on SQLite and on PostgreSQL 54329 (`MICOLD_TEST_POSTGRES_URL`).
- Refactor: the store uses `StoreHandle::run` instead of a helper of its own.
