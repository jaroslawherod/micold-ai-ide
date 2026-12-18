# Feature Specification: Coordinator creation and project selection (M12a)

**Feature Branch**: `claude/project-thread-794ikq`

**Created**: 2026-12-18

**Status**: Closed 2026-12-18 — shipped in PRs #2728 (design), #2735 (M1) and the close PR

**Input**: Issue #2451, M12a of epic #2286 (`specs/2286-coordinator/plan.md`, `mvp.md` row 8, D5): the user-only orchestrator API `create_coordinator {name, projects[]}` and `set_coordinator_projects {coordinator, projects[]}`; a coordinator record with no owner project, `coordinator_projects` as the permission, and M5's implicit coordinator (#2450) carried into the same record. Touches core `orchestrator/store.rs`; orchestrator `db/projects.rs` (read only), new `db/coordinators.rs`, `tokens.rs`, `ws.rs`, `classify.rs` (request classification) and the `client_api` `RequestBody` variants. Dependency M5 (#2450) is merged (M23 refusal codes are not used: agents have no route). Templates (M16) and the web page (M21) are deferred (D5).

## Clarifications

### Session 2026-12-18

- Q: Who is a "user" and who may create or change? → A: The caller of the user path on `/api/ws`. The owner and the operator role may create and change; a viewer is refused as `forbidden` through `may_change` (`authz.rs`). `user_ops.rs` is owner-only (`may_manage_users`) and is not the path: the requests are handled beside the other `/api/ws` project and unit requests. _(agent-resolved: `authz.rs`, `ws.rs`)_
- Q: How is an agent (coordinator or worker) refused? → A: Agents have no route to these requests. Agents use the daemon's MCP tools and the daemon link carries only peer relays; neither exposes `create_coordinator` or `set_coordinator_projects`, and `/api/ws` has no agent caller. The refusal is therefore structural: no daemon MCP tool and no link message kind carries the requests, and an MCP tool call by those names gets the existing `invalid_input` "unknown tool" answer (`mcp/tools.rs` `unknown_tool`) and changes nothing. Link control messages are typed enums, so there is no link request to send; none is added. No M23 refusal row is added. _(agent-resolved: `mcp/peer.rs`, `orchestrator/peer.rs`, `mcp/errors.rs` REFUSALS)_
- Q: What is "a project the user can access"? → A: A project in the tenant's project registry (`db/projects.rs` `list`, which filters by tenant). There is no per-user project access in the code; adding it is out of scope. One project not in the registry refuses the whole request and nothing is stored. _(agent-resolved: `db/projects.rs`, `ws.rs` `ListProjectRegistry`)_
- Q: Template parameter? → A: Optional, accepted and discarded (not stored, not interpreted); templates are M16. The minimal surface takes `name` and `projects[]` only. _(agent-resolved: mvp.md D5)_
- Q: What happens to the implicit coordinator (M5)? → A: The `coordinators` table already exists (migration `0017_units.sql`, key `(tenant_id, id)`) and `ensure_coordinator` in `db/units.rs` inserts a row named `implicit` lazily per tenant. This feature adds columns to that table; the migration backfills the `implicit` record for tenants that have units, and `ensure_coordinator` keeps creating it with the new columns. Either way the record is named `implicit`, has no creator and an empty selection. M5's unit rows keep naming it. _(agent-resolved: plan.md M12a)_
- Q: Does the selection constrain worker creation now? → A: No. Enforcement and `project_not_assigned` are M12b. M12a stores and audits the permission only. _(agent-resolved: plan.md M12b)_
- Q: What is audited? → A: Each creation and each selection change appends an audit entry (actor = the `client:<role>` value the `/api/ws` path already records through `actor()` in `ws.rs`; the user id is not needed, so a deployment without a user store still writes it. Action, target = coordinator, detail = the ids added and removed by the change) through the existing `AuditStore`. A refused request or a failed store write appends no change entry. _(agent-resolved)_
- Q: Is a name compared exactly, or trimmed and case-folded? → A: Exact byte comparison of the name as sent, as the existing registry names; only an all-whitespace name counts as empty (edge cases). `Implicit` is therefore a different name from `implicit`. Any trimming rule is a plan detail and does not change a requirement. _(agent-resolved: edge cases above; plan-level)_
- Q: Does the order of `projects[]` matter? → A: No. The selection is a set (FR-002): duplicates are stored once, order is not kept, and "unchanged" in FR-007 compares sets. _(agent-resolved: FR-002, FR-007)_
- Q: Does clarify round 1 change a requirement? → A: No: both answers record existing rules, so no further round runs. _(agent-resolved: this spec)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A user creates a coordinator with its projects (Priority: P1)

**Why this priority**: it is the milestone; M12b, M14 and M18 read the coordinator and its permission.

**Independent Test**: in-process orchestrator test on the default SQLite store: create a coordinator, read it and its selection, restart the orchestrator, read again.

**Acceptance Scenarios**:

1. **Given** a signed-in owner and projects `a` and `b` in the tenant's registry, **When** the user calls `create_coordinator {name: "api", projects: ["a","b"]}`, **Then** a coordinator record exists with that name, no owner project and the selection `a`, `b`, and the answer names its id. The same holds for an operator.
2. **Given** a created coordinator, **When** the orchestrator restarts on the same SQLite file, **Then** the record and its selection read back unchanged.
3. **Given** a name already used by another coordinator of the tenant, an empty name, or the reserved name `implicit`, **When** the user creates, **Then** the request is refused and nothing is stored.
4. **Given** a store that holds M5's implicit coordinator row, **When** the orchestrator starts after this change, **Then** the implicit coordinator exists once, named `implicit`, with no creator and an empty selection, and unit rows naming it still resolve.
5. **Given** a tenant with no coordinator row after the migration, **When** a unit is started for it, **Then** `ensure_coordinator` creates the record named `implicit` with no creator and the unit resolves it.

### User Story 2 - Only registered projects can be selected (Priority: P1)

**Why this priority**: the selection is the permission; it must never exceed what the user may reach.

**Independent Test**: create and change with a project not in the registry and as a viewer; each is refused and the store is unchanged.

**Acceptance Scenarios**:

1. **Given** project `c` is not in the tenant's registry, **When** the user creates a coordinator with `c` in `projects`, **Then** the request is refused as an unknown project and no coordinator row exists.
2. **Given** a coordinator selecting `a`, **When** the user calls `set_coordinator_projects {coordinator, projects: ["c"]}` with `c` not in the registry, **Then** it is refused as an unknown project and the selection is still `a`.
3. **Given** an unknown coordinator id, **When** the user sets a selection, **Then** the request is refused as unknown and nothing changes.
4. **Given** an empty `projects` list, **When** the user creates or sets, **Then** it is accepted: a coordinator with no project may exist and use none.

### User Story 3 - A changed selection is stored and audited (Priority: P1)

**Why this priority**: the selection is the permission, so every change to it must be traceable.

**Independent Test**: set a selection twice, read the selection and the audit trail.

**Acceptance Scenarios**:

1. **Given** a coordinator selecting `a`, **When** the user sets `a`, `b`, **Then** the stored selection is `a`, `b` and an audit entry names the actor (`client:<role>`), the coordinator and the ids added (`b`) and removed (none).
2. **Given** a set with the same list, **When** it is applied, **Then** it succeeds and appends no change entry (idempotent).
3. **Given** a creation, **When** it succeeds, **Then** one audit entry records it.

### User Story 4 - A coordinator or worker cannot create or change; a viewer is refused (Priority: P1)

**Why this priority**: a coordinator that could widen its own selection would void the permission.

**Independent Test**: enumerate the daemon MCP tool list and the link message kinds; send both requests as a viewer.

**Acceptance Scenarios**:

1. **Given** the daemon's MCP tool list and the daemon-link message kinds, **When** they are enumerated, **Then** none is `create_coordinator` or `set_coordinator_projects` (agents have no route to the requests; the link has no message kind to send).
2. **Given** an MCP tool call named `create_coordinator` or `set_coordinator_projects`, **When** it arrives, **Then** it gets the `invalid_input` "unknown tool" answer and no row or audit entry is written.
3. **Given** a viewer-role user, **When** it sends either request on `/api/ws`, **Then** it is refused as `forbidden` and nothing is written.
4. **Given** an operator-role user, **When** it sends either request, **Then** it is accepted like the owner's.

### Edge Cases

- The name `implicit` is reserved for M5's record (FR-008) and refused at creation. Empty or whitespace name, or a name over 128 bytes: refused. Duplicate project ids in `projects`: stored once. More than 256 projects: refused.
- A store write fails (disk or database error): nothing is stored, no audit entry is appended, and the caller gets an internal error.
- Concurrency (Principle II): two creates with the same name at once: exactly one succeeds, the other is refused; two sets on one coordinator both apply in some order and the stored selection is one of the two lists, never a mix.
- A selected project later removed from the registry: the selection keeps its id (M12b decides what that means); the row is not cascaded away.
- PostgreSQL: the same tables and migration exist in the PostgreSQL dialect; the store's SQL is the shared `Any` dialect (as M5).
- A selection row naming a coordinator that does not exist cannot be stored: the foreign key to `coordinators` refuses it, so the orchestrator never starts with one.
- Browser differences (Principle VI): none, no UI. The web page is M21; user-visible strings of that page get i18n keys there.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The store keeps a coordinator record per tenant: id, name (unique per tenant; `implicit` is reserved, a creation naming it is refused), creation time, and an optional creator (none for the `implicit` record); it has no owner project. It extends the existing `coordinators` table.
- **FR-002**: The store keeps `coordinator_projects`: the set of projects a coordinator may use. It is the only record of that permission.
- **FR-003**: `create_coordinator {name, projects[]}` on the user path creates the record and its selection in one atomic step, and answers with the coordinator's id. An optional `template` field is accepted and not interpreted.
- **FR-004**: `set_coordinator_projects {coordinator, projects[]}` replaces the selection in one atomic step; an unknown coordinator is refused.
- **FR-005**: Every named project must be in the tenant's project registry; one that is not refuses the whole request as an unknown project with no change.
- **FR-006**: The requests are user-only. Owner and operator may make them; a viewer is refused as `forbidden` and nothing is written. No daemon MCP tool and no daemon-link message kind carries either request, so an agent has no route; an MCP call by those names gets the `invalid_input` "unknown tool" answer and writes nothing.
- **FR-007**: A creation and a selection change that alters the list append one audit entry (actor `client:<role>`, action, target coordinator, the ids added and removed by the change, which give the before and after lists with the stored record; each list is bounded to half of a 2048-byte detail and cut with a `… +N` tail, so a very large change is recorded in part); a refused request, a failed write and an unchanged set append none.
- **FR-008**: M5's implicit coordinator is one record named `implicit` with no creator and an empty selection, whichever path creates it (the migration backfill or `ensure_coordinator`); it is never duplicated across restarts; its unit rows are untouched.
- **FR-009**: Coordinator rows and selections survive an orchestrator restart on SQLite and PostgreSQL (migration in both dialects, adding columns to the existing table).
- **FR-010**: Input limits of the edge cases are enforced by the store, not only by the caller.
- **FR-011**: M12a does not enforce the selection on worker creation (M12b).
- **FR-012**: Both requests classify as write access (`Access::Write` in `classify.rs`), so a viewer is refused as `forbidden` before any handler runs.

### Out of scope

Enforcing the selection and `project_not_assigned` (M12b); templates (M16); the web creation page and its i18n (M21); the coordinator's state area (M14); deleting or renaming a coordinator; reading coordinators through an agent-facing tool; placement (M18).

### Key Entities

- **Coordinator record**: id, tenant, name, optional creator, created time; no project. The existing `coordinators` table, extended.
- **Coordinator project**: coordinator id, project identity; the permission.

## Success Criteria *(mandatory)*

- **SC-001**: A coordinator created through the user path, with its selection, reads back identically after the orchestrator restarts on its default store, and M5's implicit coordinator exists once, named `implicit`.
- **SC-002**: Selecting a project not in the registry, an unknown coordinator, a duplicate name, the reserved name `implicit`, and an over-limit input each refuse the request and leave the store unchanged, shown by tests.
- **SC-003**: A changed selection is stored and has exactly one audit entry; an unchanged one has none.
- **SC-004**: No daemon MCP tool and no link message kind carries either request, and a viewer gets `forbidden` on both with the store and audit trail unchanged.
- **SC-005 (e2e)**: An in-process orchestrator end-to-end test drives the real user path (`/api/ws` request into the SQLite store) and the tool and message-kind enumeration plus the MCP unknown-tool answer of the agent path: it would fail without this feature because the requests would be unknown and the permission unstored. No kind-cluster scenario applies (no daemon or session is involved).
