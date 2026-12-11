# Plan drift, M2

- `.cargo/config.toml`, `Cargo.toml`: untouched; T013 decided the lld and debuginfo settings stay (numbers in `docs/development/shared-build.md`).
- `scripts/autopilot/supervisor.sh`, `crates/micold-core/src/memory.rs`: untouched; T014 kept the per-unit and per-job figures (`memory.rs` follows in M3, T018).
- `scripts/lib/memory.sh`: only sourced by `scripts/build-lock.sh`, not edited.
- `scripts/tests/shared-build-doc.test.sh`: new, the doc-check case T010 asks for (T010 names no file).
- `docs/development/shared-build.md`, `scripts/build-lock.sh`, `scripts/tests/build-lock.test.sh`: edited by T011 to T015.
