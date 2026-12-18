# Implementation Plan: Start gate and cap (M4 of #2286)

**Spec**: [spec.md](spec.md) · **Epic plan**: `specs/2286-coordinator/plan.md` (M4) · **Builds on**: 2383 (memory), 2416, 2448

## Design

- **Core `start_gate.rs` (NEW).** `StartGate` settings, `Readings`, `decide`; reuses `memory::cap` and `memory::threshold_mib`, so the script's formula stays one formula.
- **Core `daemon_config`.** `Session.start_gate`. **Core `mcp/errors.rs`.** `OpError::no_capacity`; the `no_capacity` row loses "reserved".
- **Daemon `memory.rs`.** `MemoryHub::snapshot` (the sampler's last figures). **`state.rs`.** `live_session_counts`. **`mcp/tools.rs`.** `check_start_gate` after the policy check in `create_session` and in `create_worktree` with a session, before anything exists.
- **Not touched.** The wire, `start_session`, the script (see spec clarification).

## Tests

Core: `start_gate` table tests, `daemon_config` parse. Daemon: `tests/mcp/mcp_start_gate.rs` (refusal over the tool server, nothing created; warn and room pass). Live-count refusal is covered by the core table; a daemon test would need live child processes.
