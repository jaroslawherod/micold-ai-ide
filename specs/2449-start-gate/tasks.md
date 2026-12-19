# Tasks: Start gate and cap (M4 of #2286)

**Tests**: mandatory (Constitution I). Each code task lists its test first.

**Note**: T001-T004 are code already on this branch from superseded PR #2704 (never reviewed). M1 reviews and completes that code (reviews A and B), it does not rewrite it.

## Phase 1: US1, a full daemon refuses another session (P1)

- [X] T001 [US1] Tests: `crates/micold-core/src/start_gate.rs` table tests; `crates/micold-core/src/daemon_config/tests.rs` parse.
- [X] T002 [US1] `crates/micold-core/src/start_gate.rs`, `daemon_config/mod.rs`, `mcp/errors.rs` (`no_capacity`).
- [X] T003 [US1] Test: `crates/micold-daemon/tests/mcp/mcp_start_gate.rs`; daemon `memory.rs`, `state.rs`, `mcp/tools.rs` (`check_start_gate` in `create_session` and `create_worktree` with a session).
- [X] T004 [US1] Docs: `docs/user-guide/daemon-configuration.md`, `agent-tools.md`.
- [X] T005 [US1] Red proof for the #2704 tests (D1): mutate the gate logic in `start_gate.rs` (cap, memory and load comparisons, one at a time), run the T001 and T003 tests, confirm each mutation fails a test, restore; record the runs in the ledger.
- [X] T006 [US1] Test first: rename and update `session_start_gate_defaults_to_warn_and_takes_its_limits` in `crates/micold-core/src/daemon_config/tests.rs` to expect `block`; then flip `StartGate::default` to `RuleMode::Block` in `start_gate.rs`; update `mcp_start_gate.rs` (no setting refuses); pin the gate open (`mode = "warn"` or a very large `max_load`, keeping the other config) in the shared daemon test fixtures (`crates/micold-daemon/tests/mcp/mcp_depth_limit.rs` `Fixture::new`, `crates/micold-daemon/tests/support/mcp.rs`, and every other daemon test that builds a daemon config (`daemon_config::parse` / `set_config`, e.g. `mcp_create_session.rs`) and reaches a daemon-side start) so no other daemon test hits a load or cap refusal on a busy runner; tests that set their own configuration later (a configuration is set once) use `Fixture::unconfigured()` (`mcp_role_rules.rs`, `mcp_stored_role.rs`); `mcp_start_gate.rs` stays the only test that runs the gate with defaults; update the defaults text in `daemon-configuration.md` and `agent-tools.md`.

## Phase 2: US2a, the runtime answers cap and gate (P1)

- [X] T007 [US2] Test first: `start_gate::capacity` table in `crates/micold-core/src/start_gate.rs` (worker and coordinator roles; free slots and verdict equal `decide`; no cgroup limit gives `None`); then `Capacity` and `capacity(readings, gate, role)`, with `decide(..)` = `capacity(..).verdict`.
- [X] T008 [US2] Tests first: `crates/micold-core/src/mcp/policy.rs` and `mcp/tools.rs` tests that `start_capacity` is listed and open to any role; then `Operation::StartCapacity`, its schema (no arguments) and name in core `mcp/tools.rs`, and the read-only row in `mcp/policy.rs`.
- [X] T009 [US2] Test first: `crates/micold-daemon/tests/mcp/mcp_start_capacity.rs` (the view agrees with a refusal, creates nothing); then declare `mod mcp_start_capacity;` in `crates/micold-daemon/tests/mcp/main.rs` and add daemon `mcp/tools.rs`: a shared `Readings` builder used by `check_start_gate` and the `start_capacity` handler returning `contracts/start_capacity.md`.
- [X] T010 [US2] Docs: `docs/user-guide/agent-tools.md` (the `start_capacity` tool, its result and `admit`/`reason`).

## Phase 3: US2b, the scripts retire cap and gate (P1)

- [X] T011 [US2] Tests first: `scripts/tests/autopilot-queue.test.sh` cases of `contracts/queue_pop.md` (missing and malformed `--gate` such as `MAYBE` or `FAIL` without a reason, at the cap, `FAIL`, `PASS`; replace the `AUTOPILOT_QUEUE_GATE` cases) and `scripts/tests/autopilot-bot-live.test.sh` (gate `n/a` without `--gate`).
- [X] T012 [US2] `scripts/autopilot/queue.py` (`gate()` reads the verdict; takes over `running < cap`; drops `AUTOPILOT_QUEUE_GATE` and the `supervisor.sh gate` call) and `queue.sh pop --gate PASS|FAIL "<reason>"` (header and usage text included); `scripts/autopilot/bot-live.sh` (drops the gate probe, reports the gate only with `--gate`).
- [X] T013 [US2] Test first: a `scripts/tests/supervisor.test.sh` case that `supervisor.sh cap` and `gate` exit 2 and that a search of `scripts`, `.claude`, `docs` (outside `docs/design`, `specs`) finds no call (SC-002); the case also greps for `AUTOPILOT_QUEUE_GATE`; then delete `cap_cmd`, `gate_cmd` and their memory, load and core helpers from `scripts/autopilot/supervisor.sh` and their old cases from the suite. Check first that no other script sources the helpers; `scripts/lib/memory.sh` stays.
- [X] T014 [US2] `.claude/skills/coordinator/SKILL.md` (Delegate, Queue, and Cap, priority and monitoring sections; `resume.md` rows on `--running` and `queue.sh pop`; the orchestrator-bot alias if it names them) and `.claude/skills/coordinator/supervisor.md` (resource gate) use `start_capacity` and `queue.sh pop --gate`; `.claude/skills/speckit-autopilot/schemas/queue.yml` (`about`); the `supervisor.test.sh` lines that assert the skill names the script.
- [X] T015 [US2] Tests first: update `scripts/tests/preflight.test.sh` and `scripts/tests/session-tool-list.test.sh` for the reworded `uptime` row and hint; then reword `scripts/autopilot/preflight.sh` and `scripts/image-binaries.list` (`uptime` stays required, the session probe uses it).
- [X] T016 [US2] Docs: `docs/development/shared-build.md` (cites `supervisor.sh cap` twice; cite `micold_core::memory::cap` and `start_capacity`); `docs/user-guide/daemon-configuration.md` and `agent-tools.md` say the shell cap and gate are gone and callers use the tool.

## Dependencies

T005 and T006 after T001-T004. T007 before T008, T009. T010 after T009. T011 before T012, T013. T014-T016 after T012, T013; T014 needs T009 (the tool exists).

## Implementation Strategy

M1 first: review the existing #2704 code (reviews A and B), complete it with the `block` default. M2 adds the shared decision view and the tool. M3 moves the callers and deletes the shell cap and gate. Every milestone ships its own user-guide change.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Start gate and cap, reviewed and completed 🎯 MVP

- **Tasks**: T001–T006
- **Deliverable**: a daemon refuses `create_session` and a session-starting `create_worktree` with `no_capacity` and a reason at its cap or short of memory or load; the default mode is `warn` until M5 of #2286 switches it to `block` (D7); `block` is the explicit opt-in. The existing #2704 code is reviewed and completed, not rewritten.
- **Satisfies**: US1 acceptance scenarios 1–3; FR-001 to FR-006, SC-001
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core start_gate`; `scripts/build-lock.sh cargo test -p micold-core daemon_config`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_start_gate`
- **Depends on**: —
- **Tier**: full

### M2 — The `start_capacity` tool

- **Tasks**: T007–T010
- **Deliverable**: an agent calls the read-only tool `start_capacity` and gets the cap, live counts, free worker slots and `admit` with the reason a refusal would carry. Until the coordinator role is stored (follow-up), the daemon reports `live_coordinators` 0 and the coordinator holds a worker slot; the thirds weighting is covered in core.
- **Satisfies**: US2 acceptance scenario 1; FR-007, FR-008; the `start_capacity` half of SC-002
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core start_gate`; `scripts/build-lock.sh cargo test -p micold-core mcp`; `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_start_capacity`
- **Depends on**: M1
- **Tier**: full

### M3 — Scripts retire cap and gate

- **Tasks**: T011–T016
- **Deliverable**: `supervisor.sh cap` and `gate` are gone (exit 2), `queue.sh pop` takes `--gate PASS|FAIL <reason>`, `bot-live.sh` has no gate probe, and the skill and docs name the runtime tool.
- **Satisfies**: US2 acceptance scenarios 2–3; FR-009, SC-002
- **Verify**: `bash scripts/tests/supervisor.test.sh`; `bash scripts/tests/autopilot-queue.test.sh`; `bash scripts/tests/autopilot-bot-live.test.sh`; `bash scripts/tests/preflight.test.sh`; `bash scripts/tests/session-tool-list.test.sh`
- **Depends on**: M2
- **Tier**: full
