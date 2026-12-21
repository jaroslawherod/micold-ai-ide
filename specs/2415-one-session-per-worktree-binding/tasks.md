# Tasks: One session per worktree binding (M2 of #2286)

**Input**: `specs/2415-one-session-per-worktree-binding/` (spec.md, plan.md, research.md, quickstart.md)

**Tests**: mandatory (Constitution I); each is written red first.

**Documentation**: the user guide and skill change in the milestone that ships the behaviour (Constitution VII).

## Phase 1: User Story 1 - an agent cannot put a second session in a bound worktree (P1) 🎯 MVP

- [X] T001 [US1] Tests: `crates/micold-core/tests/mcp_policy.rs`: `decide` refuses `CreateSession` and `StartSession` with `Additional::Yes` (`RefusedByPolicy`) and proceeds without it, for every `AiCli`, Default and worktree callers; replace the 776 test that said the flag changed nothing.
- [X] T002 [US1] In `crates/micold-core/src/mcp/policy.rs`: the first `decide` arm and its refusal text.
- [X] T003 [US1] Tests: `crates/micold-core/src/occupancy.rs` unit test: the agent refusal texts name the session and no flag, and `refusal_text` extends them. In the same file add `agent_refusal_text` and `agent_start_block_text`; `refusal_text` and `start_block_text` build on them.
- [X] T004 [US1] Tests: `crates/micold-daemon/tests/mcp_create_session.rs`: the flag from an agent is refused by policy on a taken and a free worktree, repeatedly, and nothing is created; `start_session` with the flag beside a live session is refused by policy and spawns nothing; the missing-CLI test expects `refused_by_policy`. In `crates/micold-daemon/src/mcp/tools.rs` and `state.rs` (`start_refusal_in`): the agent forms of the refusals.
- [X] T005 [US1] Fixtures: `crates/micold-daemon/tests/support/mcp.rs` (`add_session_beside`, `start_beside`), `mcp_cross_session.rs`, `mcp_audit_log.rs`, `mcp/mcp_lifecycle_tools.rs`, `mcp/mcp_depth_limit.rs` and `crates/micold-e2e/tests/tokens/mcp_structured.rs` build their second sessions without the agent flag.

## Phase 2: User Story 2 - resume and `/clear` keep the binding (P1)

- [X] T006 [US2] Test: `mcp_create_session.rs` `resume_and_clear_keep_the_binding`: stop, resume by `start_session` with no flag, a `/clear` conversation, resume again; same id and worktree, one session in `b`, a create refused naming it each time. (Pins 776 behaviour: green before and after.)

## Phase 3: User Story 3 - the tools say the binding is the rule (P2)

- [X] T007 [P] [US3] In `crates/micold-core/src/mcp/tools.rs` and `crates/micold-core/tests/mcp_tools_catalog.rs`: both descriptions and the flag properties state the binding; tests updated.
- [X] T008 [P] [US3] In `docs/user-guide/agent-tools.md` and `.claude/skills/orchestrator-bot/SKILL.md`: the same.
- [X] T009 [US3] Quickstart A to D.

## Dependencies

T001 before T002; T003 before the occupancy functions; T004 before its source change; T005 after T004 (the fixtures fail once the policy row lands); T007 and T008 after T002.

## Implementation Strategy

One milestone: the policy row breaks every fixture that used the flag, so the rule, the fixtures and the docs cannot ship apart without a red `main`.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Agents cannot lift the one-session binding 🎯 MVP

- **Tasks**: T001–T009
- **Deliverable**: an agent's `create_session` or `start_session` with `allow_additional_session: true` is refused by policy on every call; resume and `/clear` keep the one session; tool text, guide and skill say so.
- **Satisfies**: US1 acceptance scenarios 1–5; US2 acceptance scenarios 1–3; US3 acceptance scenarios 1–2; FR-001 to FR-008
- **Verify**: quickstart A to D
- **Depends on**: —
- **Tier**: full
