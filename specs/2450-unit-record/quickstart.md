# Quickstart: validating the unit record

1. Core: `mise run test-core` (model, `MemoryUnitStore`, serialization has no daemon).
2. Store and start path: `scripts/build-lock.sh cargo test -p micold-daemon units` (SQL store on SQLite, restart persistence, `InProcess::create` hook cases).
3. Migration: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator store_migrations` (chain from `v0017.sql`).
4. Expected: every acceptance scenario of [spec.md](spec.md) has a passing test; see [contracts/unit-store.md](contracts/unit-store.md) and [data-model.md](data-model.md).

## Results (2026-12-18, close unit)

1. `mise run test-core`: core lib 2342 passed, 1 ignored (new `unit.rs`/`store.rs` tests included). Unrelated: `terminal_history_store` `unix::the_directory_is_0700_and_the_file_0600` fails on this host (directory mode assertion; code untouched by this feature).
2. `cargo test -p micold-daemon units`: 6 passed; `--lib orchestrator::directory orchestrator::db::units`: 21 passed; `--test orchestrator -- ws_units::`: 7 passed.
3. `cargo test -p micold-daemon --test orchestrator store_migrations`: 30 passed, 1 ignored (PostgreSQL, off by default).
