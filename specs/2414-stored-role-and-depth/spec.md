# Feature Specification: Stored role and depth (coordinator|worker) (orchestrator bots M1b)

**Feature Branch**: `feat/2414_m1b-stored-role-and-depth-coordinator-worker-2286`

**Created**: 2026-12-16

**Status**: Closed 2026-12-17 — shipped in PRs #2641, #2682

**Input**: Issue #2414, M1b of epic #2286 (`specs/2286-coordinator/plan.md`, "M1b stored
role"): "Store `role` (`coordinator|worker`) and `depth` at session and worktree creation; agents
cannot set them; `neighbourhood` reports both; replaces `Role::of` in `depth.rs`. Touches: core
`depth.rs`, `worktree.rs` (`ParentLink`), `mcp/tools.rs`; daemon `mcp/tools.rs`, `catalog.rs`,
`ops.rs`. Test: daemon test for refusal and report; a role an agent passes is ignored. Depends:
M1a." Next milestones: M2 (one session per worktree) and M3 (role policy rows).

## Clarifications

### Session 2026-12-16

- Q: Which role does a session or worktree the user creates in the app get? → A: `worker`. Coordinators are created only by the user from a template (M12a), and M3 stops a coordinator writing repo files or pushing, so making every user session a coordinator would break ordinary work. _(agent-resolved: specs/2286-coordinator/plan.md#Decisions)_
- Q: What role do records written before this feature report? → A: `worker` for all of them, the same as FR-004; a depth-0 session that runs an old bot keeps working because the M3 rows warn for one release before they block. _(agent-resolved: specs/2286-coordinator/plan.md#Rollout and migration)_

## Background

M1a (`specs/2286-coordinator-m1-depth`, merged) added the daemon-side depth limit: each
worktree created through the agent tools records its **depth** on its parent link, and a create
that would pass `session.max_depth` is refused with `depth_limit`. M1a also defined a **derived**
role (`bot`, `lead`, `worker`, its FR-007), computed from depth and the maximum every time it is
asked, and had `neighbourhood` report depth and role (its FR-008; PR #2605 delivers that report).

The design decisions (`docs/design/orchestrator-roles-decisions.md`) change the role model:

- There are two roles, **coordinator** and **worker**. "Bot" stays the name users see; "coordinator"
  is the role in the runtime. The `lead` role is gone.
- Only the user creates coordinators. A worker never creates sessions; it asks its coordinator.
- Later milestones decide what a role may do (M3 role policy rows). That needs the role to be a
  fact the daemon recorded when the session or worktree was created, not a label recomputed from
  position, and not something an agent can claim.

This milestone stores the role and the depth where the session and the worktree are created,
reports them, and removes the derived role. It adds no new refusal of its own: the depth limit of
M1a is unchanged, and what a role may do is M3.

Terms:

- **Depth**: as in M1a: `default` (the project root) is 0; a worktree is its parent's depth plus
  one; a worktree with no recorded parent counts as a child of `default`, depth 1. A session's depth
  is the depth of the location it runs in.
- **Role**: `coordinator` or `worker`, recorded for a session and for a worktree when it is created.
  It does not change afterwards.
- **Creator**: who made the session or worktree: the user in the app, or an agent through the agent
  tools (MCP).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A role is recorded where it is made, and an agent cannot choose it (Priority: P1)

When a worktree or session is created, the daemon decides its role from who creates it and records
the role with its depth. An agent that creates a worktree or session through the agent tools
always makes a **worker**, whatever the call says: a `role` argument (or any attempt to name a
role, depth or coordinator) is ignored. Only a path that the user takes can make a coordinator.

**Why this priority**: The epic's rule is that only the user creates coordinators. Policy (M3),
the session binding (M2) and the registry that follows all trust the stored role; if an agent could
set it, an agent could promote itself.

**Independent Test**: From a session in `default`, create a worktree and a session through the agent
tools, once without and once with `role: "coordinator"` (and with a made-up depth); each created
worktree and session is recorded as a worker at the depth the daemon computed, and the extra
arguments change nothing and cause no error.

**Acceptance Scenarios**:

1. **Given** a session in `default`, **When** it creates a worktree through the agent
   tools, **Then** the worktree is recorded with role `worker` and depth 1.
2. **Given** the same call carrying `role: "coordinator"`, **When** it runs, **Then** the result is
   identical to the call without it: role `worker`, nothing in the call is able to change it.
3. **Given** a session in a depth-1 worktree, **When** it creates a session through the agent
   tools, **Then** the new session is recorded with role `worker` and the depth of the location it
   runs in.
4. **Given** a worktree or session made by the user in the app, **When** it is created, **Then** its
   role is recorded by the rule in FR-004 and its depth as in M1a (the app never takes a role or
   depth from a client request body).
5. **Given** a create call refused for depth (M1a's `depth_limit`), **When** it is refused, **Then**
   nothing is recorded: no role, no depth, no parent record (unchanged from M1a).

---

### User Story 2 - A session learns its stored depth and role (Priority: P1)

A session calls `neighbourhood` and reads its own depth and role, the maximum depth, and the depth
and role of each parent, sibling and child it is shown, exactly as M1a reports depth and role, but
now the role is the stored one (`coordinator` or `worker`), not a label computed from depth.

**Why this priority**: Sessions and the bot skill use `neighbourhood` to decide whether to delegate
or to do the work. A role that can be stored and reported is the visible result of the milestone.

**Independent Test**: With a chain `default` → A → B made through the agent tools and a daemon
maximum of 3, `neighbourhood` from each session reports its own stored depth and role (0 and
role worker for the session the user created in `default` (FR-004); 1 and 2 with role worker for A and B),
and each listed parent, sibling and child shows the depth and role recorded for it.

**Acceptance Scenarios**:

1. **Given** a session in a worktree an agent created, **When** it calls `neighbourhood`, **Then**
   its own entry reports `depth` as stored and `role` `worker`.
2. **Given** a session the user started in `default`, **When** it calls `neighbourhood`, **Then** it
   reports depth 0 and role `worker` (FR-004).
3. **Given** any `neighbourhood` result, **When** it lists a parent, siblings or children, **Then**
   each carries the depth and role stored for it, and the result still carries the maximum depth.
4. **Given** the maximum depth is lowered after worktrees exist, **When** a session calls
   `neighbourhood`, **Then** the stored role of every worktree is unchanged (the role is not
   recomputed from the maximum); only the maximum in the result changes.
5. **Given** a worktree or session recorded before this feature (no stored role), **When** it is
   reported, **Then** it shows role `worker` (FR-007), never an error and
   never a missing field.

---

### User Story 3 - The derived `Role::of` is gone (Priority: P2)

The derived `bot|lead|worker` label from M1a no longer exists in the code, in the tool
descriptions, in the user guide or in the orchestrator-bot skill. There is one source of truth for a
session's role: what was stored at creation.

**Why this priority**: Two roles that can disagree (one stored, one computed) would be worse than
either. It does not add behavior for a user, so it follows the other two stories.

**Independent Test**: A search of the code and docs for the derived function and for the `lead` role
finds none outside the history notes; the tool descriptions and guide name only `coordinator` and
`worker`.

**Acceptance Scenarios**:

1. **Given** the codebase after this milestone, **When** it is searched for the derived role
   function and for a `lead` or `bot` value in `neighbourhood` output, **Then** there is none; the
   role type has two values.
2. **Given** the user guide, the tool descriptions and the orchestrator-bot skill, **When** they
   describe roles, **Then** they use `coordinator` and `worker` and say the role is stored at
   creation and cannot be set by an agent.

---

### Edge Cases

- A worker at depth below the maximum: its role is still `worker`. The depth limit of M1a is the
  only creation limit this milestone applies; that a worker may not create anything is M3's rule
  and is not enforced here. The report does not claim it is.
- A removed parent: the worktree keeps the depth and role it was recorded with (M1a FR-003); a
  removed parent listed by `neighbourhood` carries the depth and role it had.
- A worktree with no recorded parent (spec 1945): an implicit child of `default`, depth 1. Its role
  and depth are recorded at creation (FR-001); one with none recorded gets the migration rule (FR-007).
- Old stored data has no role: reading it must not fail, and writing it back (a rename, a parent
  removal) must not drop the depth or role it carries.
- An agent passes `role`, `depth` or other unknown arguments to a create tool: they are ignored, and
  the call neither fails for them nor echoes them back as accepted.
- A refused call never leaves a partial record (the depth check runs first, as in M1a).
- Several sessions create at once (Principle II): each recorded role and depth depends only on the
  creator and the parent, both fixed before the call, so concurrent calls give the same answer as
  the same calls in sequence.
- Clients: the feature has no UI; the web client and the desktop app show nothing new (Principle VI).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The daemon MUST record a **role** (`coordinator` or `worker`) and a **depth** for
  every session and every worktree at the moment it is created, and MUST NOT change either
  afterwards. *(Amended by BUG-2600: the role never changes. The depth changes only when the user
  confirms an adoption, spec 1857 FR-018, which moves the worktree, every live worktree below it and
  their sessions.)* A worktree's role and depth are kept on its parent link, a session's with the session
  record. A worktree the user creates in the app gets no parent link today; it MUST still have its
  role and depth recorded (a link to `default` or a role-only record: the plan decides, the
  observable result is that `neighbourhood` reports both for it).
- **FR-002**: A worktree or session created through the agent tools MUST be recorded as a
  `worker`, whoever the caller is, including a coordinator. Its depth is the depth M1a computes
  (the parent's depth plus one for a worktree; the depth of the location for a session).
- **FR-003**: No argument of an agent tool call MAY set, raise or override a role or a depth. A
  `role`, `depth` or similar argument passed to a create tool MUST be ignored without an error, and
  the result MUST be the same as for the call without it. A caller's own role MUST be read from the
  daemon's record of its session, never from the call.
- **FR-004**: A worktree or session created by the user (the app, not the agent tools) MUST be
  recorded with a role decided by the daemon from the creation path, never from a client-supplied
  value. Every such record MUST get role `worker`: no app path creates a coordinator in this
  milestone (the user flow is M12a), so a plain session the user opens in `default` is a `worker` at
  depth 0.
- **FR-005**: The `neighbourhood` result MUST report, for the caller's own entry and for every
  listed parent, sibling and child, the **stored** `depth` and `role`, and MUST keep reporting the
  maximum depth (M1a FR-008). Existing fields keep their meaning; the values of `role` are
  `coordinator` and `worker` only.
- **FR-006**: The derived role of M1a (`bot|lead|worker`, `Role::of`) MUST be removed, with its
  tests; nothing computes a role from depth and the maximum. The tool descriptions, the user
  guide and the orchestrator-bot skill MUST describe `coordinator` and `worker`, say that the role
  is stored at creation and cannot be set by an agent, and MUST drop `bot` and `lead` as role
  values.
- **FR-007**: Data written before this feature (a parent link with a depth and no role, a session
  with neither) MUST load unchanged and MUST report a role by one fixed migration rule:
  every such record is reported as `worker` (the same value FR-004 gives a user-made record; the daemon
  never infers `coordinator`). A record read this way MUST
  keep its depth, and rewriting it MUST NOT lose a stored role or depth.
- **FR-008**: The M1a depth limit MUST behave as before: the refusal (`depth_limit`), its message,
  the check before any change and its scope are unchanged, and no depth_limit, parent or
  reconcile test of M1a or specs 1857/1945 changes outcome. The derived-role tests and the role
  assertions in #2605's neighbourhood tests are removed or rewritten for the stored role (FR-006). This milestone adds no refusal by role (that is M3).
- **FR-009**: A daemon test MUST cover the refusal and the report together (a chain up to the
  maximum: the refusal at the limit, then `neighbourhood` at each level), and MUST show that a
  role an agent passes to a create tool is ignored. A core test MUST cover the stored role of a
  parent link and the load of an old record without one.
- **FR-010**: The agent tools MUST NOT widen what any caller may see or do (spec 1857 FR-012,
  FR-015, FR-016 still hold); reporting a stored role reveals nothing a caller could not already see.

### Key Entities

- **Role**: `coordinator` or `worker`; fixed when the session or worktree is created; set by the
  daemon from the creation path, never by a caller of the agent tools. Replaces the derived
  `bot|lead|worker` label.
- **Depth**: a whole number, 0 for `default`; stored on the parent link at a worktree's creation
  (M1a) and with each session record.
- **Parent link**: the record of a worktree's parent (spec 1857), now carrying its depth and role.
- **Session record**: the daemon's record of a session, now carrying its depth and role.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of create calls made through the agent tools, the recorded role is `worker`,
  whatever arguments the call carries; a call with a `role` argument and the same call without it
  leave identical records.
- **SC-002**: A session learns its own depth and role, the maximum, and the depth and role of each
  neighbour in the one `neighbourhood` call it already makes.
- **SC-003**: The reported role of a session or worktree never changes when the maximum depth changes or
  when worktrees around it are added, moved or removed.
- **SC-004**: Every worktree and session that exists before this feature still loads, reports a
  role and keeps its depth; no depth_limit, parent or reconcile test of M1a, spec 1857 or spec 1945 changes outcome.
- **SC-005**: Lowering or raising the maximum depth changes no stored role or depth.

## Assumptions

- M1a is merged; stored depth on the parent link exists. PR #2605 (`neighbourhood` reports depth,
  role and `max_depth`) lands first; this milestone builds on it and replaces its derived role. If
  it is still open when planning starts, the plan rebases on it.
- No coordinator exists until the dedicated user flow of M12a creates one; this milestone only stores and reports the value (every record is `worker` before M12a, as plan.md M3 forbids a coordinator to write repo files, which would break ordinary sessions). The user flow that creates a coordinator is M12a, not this milestone. The stored value
  comes only from the creation path (FR-002, FR-004).
- What a role may do is M3; the one-session-per-worktree binding is M2. This milestone reports and
  stores; it enforces nothing beyond M1a's depth limit.
- The role of a session and the role of the worktree it runs in are recorded separately; they are
  both `worker` until M12a can record a `coordinator` for one of them; the two stay independent fields.
- Modules named for orientation, not as design: core `depth.rs`, `worktree.rs` (`ParentLink`) and
  `mcp/tools.rs`; daemon `mcp/tools.rs`, `catalog.rs` and `ops.rs`. The plan decides the rest.
- Reuse: M1a's spec, plan and daemon refusal test fixture are the base; this spec amends its FR-007
  and FR-008 and repeats nothing else from it.
- Out of scope: role policy (M3), session-to-worktree binding (M2), the coordinator registry and
  creation flow (M12a), per-bot limits, and any UI change.
