# Implementation Plan: Start gate and cap (M4 of #2286)

**Spec**: [spec.md](spec.md) · **Epic plan**: `specs/2286-coordinator/plan.md` (M4) · **Builds on**: 2383 (memory), 2416, 2448

## Design

- **Core `start_gate.rs` (NEW).** `StartGate` settings, `Readings`, `decide`; reuses `memory::cap` and `memory::threshold_mib`, so the script's formula stays one formula.
- **Core `daemon_config`.** `Session.start_gate`. **Core `mcp/errors.rs`.** `OpError::no_capacity`; the `no_capacity` row loses "reserved".
- **Daemon `memory.rs`.** `MemoryHub::snapshot` (the sampler's last figures). **`state.rs`.** `live_session_counts`. **`mcp/tools.rs`.** `check_start_gate` after the policy check in `create_session` and in `create_worktree` with a session, before anything exists.
- **Core `start_gate::capacity`** (FR-007): the view `decide` is built on. **Default mode** flips to `block` (`daemon_config`, docs).
- **Daemon tool `start_capacity`** (FR-008): `mcp/tools.rs` builds the readings once (shared with `check_start_gate`), calls `capacity`. Core `mcp/tools.rs` lists it; policy table: any role.
- **Scripts (FR-009).** Delete `cap_cmd`, `gate_cmd` and their helpers from `supervisor.sh` (check `scripts/lib/memory.sh` users first); `queue.py gate()` reads `--gate PASS|FAIL <reason>` from `queue.sh pop`; `bot-live.sh` drops the `supervisor.sh gate` probe; coordinator `SKILL.md` and its status/queue sections call `start_capacity`; remove the cap/gate cases of `supervisor.test.sh`, adapt `autopilot-queue*.test.sh` and `autopilot-bot-live.test.sh`.
- **Not touched.** The wire, `start_session`.

## Tests

Core: `start_gate` table tests, `daemon_config` parse. Daemon: `tests/mcp/mcp_start_gate.rs` (refusal over the tool server, nothing created; warn and room pass). Live-count refusal is covered by the core table; a daemon test would need live child processes.
