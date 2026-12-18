# Tasks: Start gate and cap (M4 of #2286)

**Tests**: mandatory (Constitution I).

## Phase 1: US1

- [X] T001 [US1] Tests: `crates/micold-core/src/start_gate.rs` table tests; `daemon_config/tests.rs` parse.
- [X] T002 [US1] `crates/micold-core/src/start_gate.rs`, `daemon_config/mod.rs`, `mcp/errors.rs` (`no_capacity`).
- [X] T003 [US1] Test: `crates/micold-daemon/tests/mcp/mcp_start_gate.rs`; daemon `memory.rs`, `state.rs`, `mcp/tools.rs`.
- [X] T004 [US1] Docs: `docs/user-guide/daemon-configuration.md`, `agent-tools.md`.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Start gate and cap 🎯 MVP

- **Tasks**: T001–T004
- **Deliverable**: a daemon refuses `create_session` with `no_capacity` and a reason when at its cap or short of memory or load (block mode); warns by default.
- **Satisfies**: US1 scenarios 1–3; FR-001 to FR-006, SC-001
- **Verify**: `cargo test -p micold-core start_gate`; `cargo test -p micold-daemon --test mcp mcp_start_gate`
- **Depends on**: —
- **Tier**: full
