# Tasks: Start gate and cap (M4 of #2286)

**Tests**: mandatory (Constitution I).

## Phase 1: US1

- [X] T001 [US1] Tests: `crates/micold-core/src/start_gate.rs` table tests; `daemon_config/tests.rs` parse.
- [X] T002 [US1] `crates/micold-core/src/start_gate.rs`, `daemon_config/mod.rs`, `mcp/errors.rs` (`no_capacity`).
- [X] T003 [US1] Test: `crates/micold-daemon/tests/mcp/mcp_start_gate.rs`; daemon `memory.rs`, `state.rs`, `mcp/tools.rs`.
- [X] T004 [US1] Docs: `docs/user-guide/daemon-configuration.md`, `agent-tools.md`.

## Phase 2: US2 (scripts retire)

- [ ] T005 [US2] Tests then code: `start_gate::capacity` table test in `crates/micold-core/src/start_gate.rs`; default mode `block` (`daemon_config` test).
- [ ] T006 [US2] Test: `crates/micold-daemon/tests/mcp/mcp_start_capacity.rs` (view agrees with a refusal, creates nothing); tool `start_capacity` in core and daemon `mcp/tools.rs`, policy table.
- [ ] T007 [US2] Tests first: `queue.sh pop --gate` cases in the queue suite, `bot-live.sh` without a gate probe; then `queue.py` (keeps `running < cap`), `queue.sh`, `bot-live.sh`, `.claude/skills/coordinator/supervisor.md`, `.claude/skills/speckit-autopilot/schemas/queue.yml`, `preflight.sh`, `image-binaries.list`; delete `cap`, `gate` and helpers from `supervisor.sh` and their cases from `supervisor.test.sh`.
- [ ] T008 [US2] `.claude/skills/coordinator/SKILL.md` (and the orchestrator-bot alias if it names them), `docs/user-guide/daemon-configuration.md`, `agent-tools.md`.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Start gate and cap 🎯 MVP

- **Tasks**: T001–T004
- **Deliverable**: a daemon refuses `create_session` with `no_capacity` and a reason when at its cap or short of memory or load (block mode); warns by default.
- **Satisfies**: US1 scenarios 1–3; FR-001 to FR-006, SC-001
- **Verify**: `cargo test -p micold-core start_gate`; `cargo test -p micold-daemon --test mcp mcp_start_gate`
- **Depends on**: —
- **Tier**: full

### M2 — Scripts retire cap and gate

- **Tasks**: T005–T008
- **Deliverable**: `start_capacity` tool; default `block`; `supervisor.sh cap` and `gate` deleted, callers moved to the runtime.
- **Satisfies**: US2 scenarios 1–3; FR-007 to FR-009, SC-002
- **Verify**: `cargo test -p micold-core start_gate`; `cargo test -p micold-daemon --test mcp mcp_start_capacity`; `scripts/tests/supervisor.test.sh`; the queue and bot-live suites
- **Depends on**: M1
- **Tier**: full
