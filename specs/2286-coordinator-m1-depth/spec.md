# Feature Specification: Depth limit and roles on the worktree parent chain (orchestrator bots M1)

**Feature Branch**: `feat/2286_epic-orchestrator-bots-top-level-sessions-that`

**Created**: 2026-12-09

**Status**: Closed 2026-12-17 — shipped in PRs #2535, #2605, #2678

**Input**: Epic #2286, milestone M1 "depth and roles in the daemon" (`specs/2286-coordinator/plan.md`):
"Setting `orchestrator.max_depth`; creation of a worktree or session whose parent chain would exceed
it is refused with a clear reason; `neighbourhood` reports `depth` and `role` (bot, lead, worker).
*Test:* in-process daemon test for the refusal and for `neighbourhood`." Issue gap 1: "Depth limit:
#1857 allows any nesting; nothing caps it."

## Background

Spec 1857 gave every worktree created through the agent tools a **parent**: the worktree (or
`default`, the project root) whose session created it. Spec 1945 made a worktree with no recorded
parent an implicit child of `default`. Sessions in child worktrees can create worktrees of their
own, so agent trees can grow without bound: spec 1857 says "no nesting limit applies to the link
itself". The orchestrator-bot skill (M0, `.claude/skills/orchestrator-bot/SKILL.md`) asks children
to stop at a depth limit only through their prompt; a child that ignores the prompt is not stopped.

This milestone moves the limit into the daemon and lets each session learn where it stands.

Terms:

- **Depth** of a location: `default` (the project root) is depth 0. A worktree's depth is its
  parent's depth plus one; a worktree with no recorded parent counts as a child of `default`
  (spec 1945), so it is depth 1. A session's depth is the depth of the location it runs in.
- **Maximum depth**: the deepest worktree the agent tools may create, a daemon setting.
- **Role** of a location, derived from its depth: **bot** at depth 0, **worker** at the maximum
  depth (it may not create child worktrees), **lead** at any depth in between (it may).

## Clarifications

### Session 2026-12-09

- Q: What is the maximum-depth setting called and where does it live in `daemon.toml`: under
  `[orchestrator]` as the epic plan says, daemon-wide under another table, or per project? → A:
  `session.max_depth` in the daemon-wide `[session]` table, one value for every project the daemon
  serves. `[orchestrator]` cannot hold it: the table's presence means "this daemon connects to an
  orchestrator", `orchestrator.url` is then required (rule O1), and it may not be set together with
  `[orchestrator_link] enabled = true` (rule L2), so a standalone daemon could not set the limit.
  `[[projects]]` entries carry only a path and a remote. `[session]` already holds the settings
  that apply to every session, and the agent tools are those sessions' tools. The plan's
  `orchestrator.max_depth` is superseded. _(agent-resolved:
  docs/user-guide/daemon-configuration.md#orchestrator,
  crates/micold-core/src/daemon_config/validate.rs#O1/L2,
  crates/micold-core/src/daemon_config/mod.rs#Project)_
- Q: Does a change to the maximum depth need a daemon restart, and what happens to an invalid value
  edited into a running daemon's file? → A: no restart: `[session]` is a live table, so a new value
  is in force within 5 seconds of the edit, for the next create call; an invalid value at live
  reload is ignored with the whole edit, the last good configuration (and its maximum) stays in
  force, and the error is reported as `last_error`, as for any other invalid edit. At start-up an
  invalid value stops the daemon as before. _(agent-resolved:
  docs/user-guide/daemon-configuration.md#loading-and-live-reload)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A runaway tree is stopped by the daemon (Priority: P1)

A bot session in `default` delegates to children, which delegate further. However the prompts are
written, and whatever a child decides, no agent can create a worktree deeper than the maximum
depth. The attempt fails with a reason the agent can act on (pass the work up to its parent).

**Why this priority**: This is gap 1 of the epic and the reason for the milestone: an unbounded
tree costs compute and makes question routing (M4) and recovery (M5) unbounded too.

**Independent Test**: With the maximum depth at its default (3), create through the agent tools a
chain `default` → A (1) → B (2) → C (3); from C's session, create another worktree; the call is
refused, the reason names the attempted depth 4 and the limit 3, and no worktree, branch or
directory is created.

**Acceptance Scenarios**:

1. **Given** the maximum depth is 3 and a session in a depth-2 worktree, **When** it creates a
   worktree, **Then** the worktree is created at depth 3.
2. **Given** the maximum depth is 3 and a session in a depth-3 worktree, **When** it creates a
   worktree, **Then** the call is refused with a reason naming the attempted depth (4), the
   maximum (3) and the setting that sets it, and nothing is created (no worktree, branch,
   directory or parent record).
3. **Given** the maximum depth is 3 and a caller that names an explicit parent at depth 3 (FR-002
   and FR-016 of spec 1857), **When** it creates a worktree, **Then** the call is refused in the
   same way: the depth counts from the named parent, not from the caller.
4. **Given** a session in `default`, **When** it creates a worktree, **Then** the worktree is at
   depth 1, whatever the maximum depth is.
5. **Given** a worktree deeper than the current maximum (it existed before the maximum was
   lowered), **When** a caller creates a new session in it through the agent tools, **Then** the
   call is refused with the same kind of reason; **When** a caller starts or resumes a session that
   already exists there, **Then** that is allowed.

---

### User Story 2 - A session knows its depth and role (Priority: P1)

A session asks `neighbourhood` and learns, in the same call it already uses to see its parent,
siblings and children, how deep it is, what role it has, and what the maximum depth is, so it can
decide whether to delegate or do the work itself without counting the chain by hand.

**Why this priority**: The refusal alone tells a child it went too far only after it tried; the
role lets the bot skill and the children plan for the limit up front, and replaces the prompt-only
depth header of M0.

**Independent Test**: With the chain `default` → A → B → C and maximum 3, call `neighbourhood` from
a session in `default`, A, B and C; each reports depth 0, 1, 2, 3 and role bot, lead, lead, worker,
and the maximum 3; each listed parent, sibling and child carries its own depth and role.

**Acceptance Scenarios**:

1. **Given** a session in `default`, **When** it calls `neighbourhood`, **Then** its own entry
   reports depth 0 and role `bot`, and the result reports the maximum depth.
2. **Given** a session in a worktree at depth d with 0 < d < maximum, **When** it calls
   `neighbourhood`, **Then** its own entry reports depth d and role `lead`.
3. **Given** a session in a worktree at the maximum depth, **When** it calls `neighbourhood`,
   **Then** its own entry reports role `worker`.
4. **Given** any `neighbourhood` result, **When** it lists a parent, siblings or children, **Then**
   each listed worktree carries its depth and role, computed by the same rule.
5. **Given** a worktree with no recorded parent, **When** its session calls `neighbourhood`,
   **Then** it reports depth 1.
6. **Given** a bot started with `depth=2` under a daemon maximum of 3, **When** it delegates,
   **Then** its depth-2 children are told to act as workers, and `neighbourhood` still reports them
   `lead`; **Given** `depth=4` under a maximum of 3, **Then** the bot uses 3 and tells the user.

---

### User Story 3 - The operator sets the limit (Priority: P2)

The person running the daemon lowers or raises the maximum depth for their setup within the
allowed range, without a restart, and gets a clear error for a value outside it.

**Why this priority**: The default (3) suits the bot skill; some setups want a flatter tree (1: the
bot's children may not delegate) or one level more. The hard maximum keeps any setup bounded.

**Independent Test**: Start the daemon with the setting at 1, 4, absent, 0 and 5: 1 and 4 apply,
absent applies 3, and 0 and 5 stop start-up with an error naming the setting and the range 1 to 4.
Then, on the running daemon, edit the value from 3 to 2: within 5 seconds a create at depth 3 is
refused; edit it to 5: the edit is ignored, 2 stays in force, and the error is reported.

**Acceptance Scenarios**:

1. **Given** no maximum-depth setting, **When** the daemon starts, **Then** the maximum depth is 3.
2. **Given** a setting of 1 to 4, **When** the daemon starts, **Then** that value is the maximum.
3. **Given** a setting below 1 or above 4 (or not a whole number), **When** the daemon starts,
   **Then** it refuses the configuration with an error naming the setting and the allowed range,
   as for any other invalid setting.
4. **Given** the maximum is lowered while worktrees deeper than it exist, **When** the daemon
   starts or reloads the file, **Then** those worktrees and their sessions stay as they are; only new creation is
   limited (User Story 1, scenario 5).
5. **Given** a running daemon, **When** the setting is changed to another value from 1 to 4,
   **Then** the new maximum is in force within 5 seconds without a restart, for creation and for
   `neighbourhood`'s depth, role and maximum.
6. **Given** a running daemon, **When** the setting is changed to a value outside 1 to 4, **Then**
   the edit is ignored, the last valid maximum stays in force, and the error naming the setting and
   the range is reported as the configuration's last error.

---

### Edge Cases

- A parent worktree was removed (spec 1857, User Story 3): a worktree's depth is fixed when it is
  created and does not change when an ancestor is removed or renamed, so its role does not change
  either. Its children are still limited by it.
- A worktree created before this feature, whose chain passes through a removed parent: its depth
  is counted as far as the chain can be followed, and the removed parent counts as a direct child
  of `default` (depth 1), the same rule as an unparented worktree.
- A live directory named `default` that is a worktree (spec 1945, D2) is not the project root: it
  has no recorded parent, so it is depth 1 (FR-002), role by FR-007, and its recorded children are
  depth 2.
- A caller whose own worktree cannot be determined: spec 1857 creates the worktree unparented; it
  is depth 1 and never refused for depth.
- The maximum is 1: a session in `default` may create worktrees (depth 1, role `worker`); no
  session in a worktree may create a child worktree.
- Creating a session in one's own worktree, or in a sibling's or child's worktree within the
  limit, is not a deeper level: sessions do not nest, only worktrees do.
- A refused call never leaves a partial result: the depth check runs before any git, file or
  record change.
- Several sessions create worktrees at the same time (Principle II): each new worktree's depth
  depends only on its own parent, which exists and is fixed before the call, so concurrent calls
  get the same answer as the same calls one after another.
- The parent is deleted while a child create naming it is in flight: the create is refused as for
  a parent that does not exist (spec 1857 FR-002), or succeeds with the depth the parent had; it
  never gets a depth of 0 or an unbounded one.
- Clients: the feature has no UI; the web client and the desktop app show nothing new, so there is
  no browser difference (Principle VI).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The daemon MUST have a maximum-depth setting with default 3 and allowed values 1 to 4
  inclusive. A value outside that range MUST be refused at configuration load with an error naming
  the setting and the range. The setting is `session.max_depth` in the daemon configuration, one
  value for every project the daemon serves. It is live: a valid change is in force within 5
  seconds without a restart; an invalid change at live reload keeps the last valid configuration
  and is reported, as for every other key of `[session]`.
- **FR-002**: Each location MUST have a depth: 0 for `default`; parent's depth plus one for a
  worktree with a recorded parent; 1 for a worktree with no recorded parent.
- **FR-003**: The depth reported for a worktree MUST be the same before and after an ancestor is
  renamed or removed, a daemon restart, or a relocation of the project (as spec 1857 FR-005
  requires of the parent link).
- **FR-004**: Creating a worktree through the agent tools MUST be refused when the new worktree's
  depth (its parent's depth plus one, whether the parent is the caller's location or named
  explicitly) would be greater than the maximum depth. The refusal MUST happen before any worktree,
  branch, directory or parent record is created.
- **FR-005**: Creating a new session through the agent tools in a worktree whose depth is greater
  than the maximum depth MUST be refused. Starting or resuming an existing session there MUST NOT
  be refused for depth.
- **FR-006**: A depth refusal MUST be reported as its own error kind, distinct from "not found",
  "refused by scope" and "needs confirmation", with a message that names the attempted depth, the
  maximum depth and the setting, and tells the caller to hand the work to its parent.
- **FR-007**: The role of a location MUST be `bot` at depth 0, `worker` at depth equal to or
  greater than the maximum depth, and `lead` otherwise. For a maximum of 1, a depth-1 worktree is a
  `worker`.
- **FR-008**: The `neighbourhood` result MUST report the maximum depth, and the caller's own entry
  and every listed parent, sibling and child worktree MUST carry `depth` and `role`. A removed
  parent carries the depth and role it had; existing fields of the result MUST keep their meaning.
- **FR-009**: The depth limit MUST apply to every caller of the agent tools, the session in
  `default` included, and MUST NOT widen what any caller may see or do (spec 1857 FR-012, FR-015,
  FR-016 still hold; a depth refusal never reveals a worktree the caller may not see).
- **FR-010**: The user guide for the agent tools MUST describe depth, role, the maximum-depth
  setting with its default and range, and the refusal; the daemon configuration reference MUST
  list the setting; spec 1857's "no nesting limit" edge case MUST be marked amended by this spec;
  and the orchestrator-bot skill MUST stop telling the bot that nothing in the daemon enforces the
  depth, and use `neighbourhood`'s depth, role and maximum instead of a depth it counts itself.
- **FR-010a**: The orchestrator-bot skill's `depth=` argument MUST become an optional, stricter
  limit: absent means the daemon maximum; a value above the daemon maximum MUST be lowered to it,
  and the bot MUST tell the user it did so. A child whose depth equals the bot's limit is told in
  its prompt to act as a worker (create no child worktrees) even when the daemon reports it a
  `lead`; the daemon's role and refusal always follow the daemon maximum only.

### Key Entities

- **Depth**: a whole number per location (0 for `default`), fixed at a worktree's creation, except that adopting it (spec 1857 FR-018, BUG-2600) moves it.
- **Maximum depth**: one setting, `session.max_depth`, 1 to 4, default 3, daemon-wide and live.
- **Role**: `bot`, `lead` or `worker`, derived from depth and the maximum; not stored, not set by
  anyone.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 100% of attempts through the agent tools, no worktree deeper than the maximum
  depth is created, whatever the caller's prompt says.
- **SC-002**: Every refused attempt leaves zero new worktrees, branches, directories or parent
  records, and its message lets the caller see in one read why it was refused and what limit
  applies.
- **SC-003**: A session learns its depth, role and the maximum in one call it already makes
  (`neighbourhood`), with no extra lookups up the chain.
- **SC-004**: An operator changes the maximum with one setting, in force within 5 seconds without a
  restart; an invalid value is reported when the file is loaded (stopping start-up, or kept out at
  live reload), never discovered later at a refused call.
- **SC-005**: Existing worktrees, sessions and parent links behave exactly as before for every tree
  no deeper than the default maximum (3): no existing test of spec 1857 or 1945 changes outcome.

## Assumptions

- The limit applies to the agent tools (MCP) only. The user's own actions in the app (the
  create-worktree dialog, opening a session) are not limited: the dialog creates unparented
  worktrees (depth 1), and a user may always open a session wherever a worktree exists.
- Role is positional for this milestone: a session in `default` is a `bot` whether or not it runs
  the orchestrator-bot skill. Binding a bot to a record is M2 (bot registry); per-bot limits and
  role-based permissions are M6. Role is reported, not enforced beyond the depth limit itself.
- "Lead" and "worker" mean "may" and "may not create child worktrees", not "has" or "has not
  created any": the role is known before any child exists and does not change as children come
  and go.
- The plan's test (an in-process daemon test of the refusal, by the caller's own location and by
  an explicit parent, of a new session in a too-deep worktree, and of `neighbourhood` at every
  level of a chain up to the maximum) is the acceptance evidence for User Stories 1 and 2.
- Lowering the maximum never deletes, moves or stops anything; it only limits new creation.
- One maximum applies to every project the daemon serves (Clarifications, session 2026-12-09).
- Out of scope: the bot registry (M2), cross-project tools (M3), the question inbox (M4), recovery
  (M5), policy and per-bot limits (M6), and any change to the sidebar.
