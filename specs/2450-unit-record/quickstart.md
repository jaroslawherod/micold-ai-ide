# Quickstart: validating the unit record

1. Core: `mise run test-core` (model, `MemoryUnitStore`, serialization has no daemon).
2. Store and start path: `scripts/build-lock.sh cargo test -p micold-daemon units` (SQL store on SQLite, restart persistence, `InProcess::create` hook cases).
3. Migration: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator store_migrations` (chain from `v0017.sql`).
4. Expected: every acceptance scenario of [spec.md](spec.md) has a passing test; see [contracts/unit-store.md](contracts/unit-store.md) and [data-model.md](data-model.md).
