# Tasks: MCP chooses model, effort and permission mode for new sessions (#2226)

**Input**: spec.md, plan.md, contracts/mcp-tools.md. Test-first (Constitution I): each test task
precedes the code it covers. Cloud: no mise; use `scripts/gate.sh` and `scripts/build-lock.sh cargo ...`.

## Phase 1: Core parser (US3, US1, US2)

- [ ] T001 [P] Failing unit tests in `crates/micold-core/src/mcp/tools.rs` for `session_parameters`: five modes, `default` model/effort, bad mode/effort, blank model, bypass without `confirm_bypass`, `forces_structured` (not true for `confirm_bypass` alone), schemas list accepted values (FR-001..005).
- [ ] T002 Add `SessionParameters`, `session_parameters(args)`, `parse_permission_mode`, `forces_structured`, `audit_fields`; add `parameters` to `Operation::CreateSession` and `StartSession`; extend schemas and descriptions (FR-001..005).

## Phase 2: Daemon (US1, US2, US3, US4)

- [ ] T003 Write the failing e2e `crates/micold-daemon/tests/mcp_session_parameters.rs` (pattern: `mcp_default_prompt.rs`, `support/structured.rs` `fake_stream_cli()`, `argv-record`) and register it as `[[test]]` in `crates/micold-daemon/Cargo.toml`. Cases: each of five modes; model; effort; all three; `create_worktree` with `start`; refusals (bad mode, bad effort, blank model, unconfirmed bypass, non-structured CLI, bad worktree parameter) leave catalog and worktree list unchanged; no-parameter call unchanged, no `--model`/`--effort`; reply fields; audit line (FR-006..014).
- [ ] T004 Make `DaemonState::keep_model` / `keep_effort` (`state.rs:5800`, `:5857`) `pub(crate)`; no control request is sent for a never-started session.
- [ ] T005 `ops::NewSession` gains `parameters`; `create_session_with_prompt` creates Structured via `create_session_in_mode` (mode or Auto), stores model/effort before `start_announced`, rolls back with `delete_session` on a failed store (FR-006, FR-008, FR-009, FR-011, FR-012); `create_worktree_with_session` carries the parameters.
- [ ] T006 In `crates/micold-daemon/src/mcp/tools.rs`, refuse forcing parameters when the provider's `structured_args()` is `None`, before the occupancy check and worktree creation (FR-006, FR-007); `session_reply` adds `permission_mode`, `model`, `effort` (FR-010).
- [ ] T007 Audit line gains parameter names and values (never the prompt) and the `bypass` marker (FR-013).
- [ ] T008 Document the four arguments in `docs/user-guide/agent-tools.md` (Constitution VII).
- [ ] T009 Run the targeted tests and `scripts/gate.sh`; quickstart steps 1-3.

## Dependencies

T001 -> T002. T003 first among daemon tasks; T004 -> T005 -> T006, T007; T008 and T009 last.

## Implementation Strategy

One milestone: parser, create path, reply, audit, docs and e2e land together, since the e2e is the
only observable proof and a half-wired parameter would be a silent no-op on main.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — MCP session parameters 🎯 MVP

- **Tasks**: T001–T009
- **Deliverable**: `create_session` and `create_worktree` accept `model`, `effort`, `permission_mode`, `confirm_bypass`; the created structured session launches with them, invalid input is refused before anything is created, and calls are audited.
- **Satisfies**: US1–US4 acceptance scenarios; FR-001–FR-014
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_session_parameters` and `cargo test -p micold-core mcp::tools`; quickstart steps 1-3
- **Depends on**: —
- **Tier**: full
