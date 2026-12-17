# Feature Specification: One session per worktree binding (orchestrator bots M2)

**Feature Branch**: `claude/project-thread-urz4xh`

**Created**: 2026-12-17

**Status**: Draft

**Input**: Issue #2415, M2 of epic #2286 (`specs/2286-orchestrator-bots/plan.md`, "M2 session-to-worktree
binding"): "One session per worktree at `create_session` and `start_session`; resume reuses the
binding; the check runs on every tool call. Touches: core `session.rs` (`SessionLocation`),
`mcp/policy.rs`; daemon `ops.rs` (`start_session`), `state.rs`, `mcp/tools.rs`. Test: second session
in a worktree refused; resume and `/clear` keep the binding. Depends: M1b."

## Clarifications

### Session 2026-12-17

- Q: The plan says nothing stops several sessions in one worktree, but feature 776 already refuses a second one. What is left to build? → A: 776 made the rule a **soft limit**: a caller that passes `allow_additional_session: true` gets a second session, and the tool text says an agent may set it. M2 makes the rule a **binding for agents**: no agent can lift it. The person's own flag (the app's wire request) stays as 776 built it. _(agent-resolved: docs/design/orchestrator-roles-orca-analysis.md#1 "enforced by the daemon", plan.md M2, specs/776-one-session-per-worktree FR-015)_
- Q: Does the binding block a plain shell terminal beside an agent session? → A: No change in this feature: occupancy counts every un-archived session as 776 defines it. The analysis's "refuse only a second agent session" is a later refinement and out of scope. _(agent-resolved: specs/776-one-session-per-worktree/spec.md, M2 scope in the issue)_
- Q: How are the coordinators' own state worktrees handled? → A: Not here; they arrive with M12a and M14, which depend on this binding. _(agent-resolved: specs/2286-orchestrator-bots/plan.md, dependency table)_

## Background

Today a worktree (or the project root, `SessionLocation::Default`) holds at most one session (feature
776): `occupancy` in `crates/micold-core/src/occupancy.rs` says whether a location is taken, the
daemon refuses a second `create_session` and a `start_session` beside a live session, and a
`/clear` or a resume keeps the one session. The limit has an escape hatch, `allow_additional_session`,
on the wire request and on the `create_session` and `start_session` tools, and the tool text tells
an agent it may set it. The orchestrator's ownership model (one writer per tree, one owner for every
event, `docs/design/orchestrator-roles-orca-analysis.md` section 1) needs the binding to hold against
an agent's own choice.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An agent cannot put a second session in a bound worktree (Priority: P1) 🎯 MVP

A session calls `create_session` for a worktree that already has a session, and passes
`allow_additional_session: true`. The call is refused by policy and nothing is created.

**Why this priority**: it is the whole binding; without it any agent can double the sessions in one
tree.

**Independent Test**: in-process daemon test: a caller creates one session in worktree `b`; a second
create with the flag is refused with category `refused_by_policy`; the catalog holds one session.

**Acceptance Scenarios**:

1. **Given** worktree `b` has a session, **When** an agent calls `create_session` for `b` without the flag, **Then** it is refused as a conflict naming the occupant (unchanged from 776).
2. **Given** worktree `b` has a session, **When** an agent calls `create_session` for `b` with `allow_additional_session: true`, **Then** it is refused by policy, and the catalog is unchanged.
3. **Given** a stopped session and another of its worktree running (a catalog written before 776), **When** an agent calls `start_session` on the stopped one with the flag, **Then** it is refused by policy and nothing is spawned.
4. **Given** worktree `c` has no session, **When** an agent calls `create_session` for `c` with the flag, **Then** it is refused by policy too: the flag is never accepted from an agent, whether or not the worktree is taken.
5. **Given** the same refused call is made again later, with no restart in between, **Then** it is refused again: the rule is decided on every call.

---

### User Story 2 - Resume and `/clear` keep the binding (Priority: P1)

A session that stops and starts again, or that follows a `/clear` to a new conversation, is still the
one session of its worktree.

**Independent Test**: in-process daemon test: create a session in `b`; stop it; `start_session` on it
without the flag succeeds and the session id and location are unchanged; a `create_session` for `b`
is still refused. Repeat after the daemon follows a `/clear` conversation.

**Acceptance Scenarios**:

1. **Given** a stopped session that is the only one of `b`, **When** an agent calls `start_session` on it without the flag, **Then** it starts, with the same id and the same location.
2. **Given** that session followed a `/clear` (its conversation changed), **When** a second `create_session` for `b` is attempted, **Then** it is refused naming the same session id.
3. **Given** the session was resumed, **Then** the catalog still holds exactly one un-archived session in `b`.

---

### User Story 3 - The tools say the binding is the rule (Priority: P2)

The `create_session` and `start_session` descriptions, the user guide and the orchestrator-bot skill
say that an agent never adds a second session to a worktree, and that only the person can.

**Acceptance Scenarios**:

1. **Given** the tool catalogue, **When** its descriptions are read, **Then** neither says an agent may set `allow_additional_session`; both say it is refused by policy for an agent.
2. **Given** `docs/user-guide/agent-tools.md`, **Then** it says the same.

### Edge Cases

- A person's own request on the wire (`SessionCreate`, `SessionStart` with `allow_additional_session`) behaves as in 776: unchanged.
- Daemon-internal creation (an order, a work order, the orchestrator route) is not an MCP call and is unchanged.
- A non-boolean flag is still an input error, decided before policy.
- A missing CLI still fails as a service error when the flag is absent; with the flag, policy refuses first.
- A catalog written before 776 with two sessions in one worktree still loads and opens; the binding only refuses what an agent adds.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `create_session` and `start_session` called by an agent with `allow_additional_session: true` MUST be refused by policy (`refused_by_policy`), whether or not the worktree has a session, before anything is created, spawned or confirmed.
- **FR-002**: The refusal MUST be decided by the pure policy table (`mcp/policy.rs` `decide`), so it is checked on every call and is pinned by a table test.
- **FR-003**: Without the flag, `create_session` for a taken worktree and `start_session` beside a live session MUST keep refusing as a conflict naming the occupant (776 FR-003, FR-013).
- **FR-004**: `start_session` on a session of an un-taken worktree (stopped, failed, resumable, or after a `/clear`) MUST work without the flag and MUST leave the session's id and location unchanged.
- **FR-005**: After a resume or a `/clear`, a `create_session` for the same worktree MUST still be refused, naming the same session.
- **FR-006**: The wire requests keep the soft limit (776 FR-015); daemon-internal creation is unchanged.
- **FR-007**: The two tool descriptions, `docs/user-guide/agent-tools.md` and `.claude/skills/orchestrator-bot/SKILL.md` MUST state FR-001 and no longer say an agent may set the flag.
- **FR-008**: Existing in-process tests that used the flag as a fixture shortcut MUST be changed to build the same state by another means (a seeded catalog or a wire request), not deleted.

### Key Entities

- **Binding**: the pair (session, `SessionLocation`) stored on the session record at creation. Not a new field: `SessionLocation` is the binding, and `occupancy` reads it.
- **Additional request**: `occupancy::Additional`, `Yes` only from a person.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A daemon test for each of US1 scenarios 2 to 4 fails on `origin/main` (the call succeeds there) and passes after the change.
- **SC-002**: The resume and `/clear` tests of US2 pass before and after (they pin existing behaviour, FR-004, FR-005), and run in the same file as the refusal tests.
- **SC-003**: A table test in `micold-core` shows `decide` refusing both operations with the flag and proceeding without it, for every `AiCli`.
- **SC-004**: `rg "may set allow_additional_session|an agent is refused unless"` finds nothing in code, the guide or the skill.

## Assumptions

- Modules touched: `micold-core` `mcp/policy.rs`, `mcp/tools.rs` (descriptions), `occupancy.rs` (doc); `micold-daemon` `mcp/tools.rs`; tests under `crates/micold-daemon/tests/` and `crates/micold-e2e`.
- `session.rs` (`SessionLocation`) and `state.rs`, `ops.rs` need no code change: the occupancy and start checks already live there (776); the issue's touch list is an upper bound.
- No wire or persistence change, so no protocol version bump.
