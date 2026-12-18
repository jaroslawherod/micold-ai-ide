# Quickstart: validating coordinator creation

1. Core: `cargo test -p micold-core coordinator` (model, memory store, classify, MCP catalog and unknown-tool answer).
2. Store: `scripts/build-lock.sh cargo test -p micold-daemon coordinators` (SQL store on SQLite, `ensure_coordinator` naming).
3. Migration: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator store_migrations`.
4. End to end: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_coordinators::` (in-process orchestrator over `/api/ws`, SC-005).
5. Drift: `scripts/api-types.sh --check` and `cargo test -p micold-core --test main client_api`.
6. Expected: every acceptance scenario of [spec.md](spec.md) has a passing test; see [contracts/coordinator-api.md](contracts/coordinator-api.md), [contracts/coordinator-store.md](contracts/coordinator-store.md) and [data-model.md](data-model.md).

## Results (close, 2026-12-18)

Run on the M1 head (`abdf19958`) and again in the close unit:

- Steps 1-3: core coordinator, classify and memory-store tests 53 passed at the M1 head (52 after the close removed one duplicate test, T019); daemon `orchestrator::tokens` and `orchestrator::db::coordinators` 23 passed, 1 ignored (the PostgreSQL concurrent-set test, CI's); `store_migrations` green on SQLite (PostgreSQL in CI).
- Step 4: `ws_coordinators` (with `ws_viewer` and `store_migrations`) 46 passed, 1 ignored.
- Step 5: `scripts/api-types.sh --check` current; `cargo test -p micold-core --test main client_api` 11 passed (M1 unit, at `451b7b910`; wire unchanged since).
- Step 6: every acceptance scenario maps to a passing test: [tdd/verification.md](tdd/verification.md), *Traceability*.
