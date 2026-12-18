# Quickstart: validating coordinator creation

1. Core: `cargo test -p micold-core coordinator` (model, memory store, classify, MCP catalog and unknown-tool answer).
2. Store: `scripts/build-lock.sh cargo test -p micold-daemon coordinators` (SQL store on SQLite, `ensure_coordinator` naming).
3. Migration: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator store_migrations`.
4. End to end: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_coordinators::` (in-process orchestrator over `/api/ws`, SC-005).
5. Drift: `scripts/api-types.sh --check` and `cargo test -p micold-core --test client_api_schema`.
6. Expected: every acceptance scenario of [spec.md](spec.md) has a passing test; see [contracts/coordinator-api.md](contracts/coordinator-api.md), [contracts/coordinator-store.md](contracts/coordinator-store.md) and [data-model.md](data-model.md).
