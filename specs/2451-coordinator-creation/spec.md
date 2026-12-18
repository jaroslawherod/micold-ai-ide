# Feature Specification: Coordinator creation and project selection (M12a)

**Feature Branch**: `claude/project-thread-794ikq`

**Created**: 2026-12-18

**Status**: Draft

**Input**: Issue #2451, M12a of epic #2286 (`specs/2286-coordinator/plan.md`, `mvp.md` row 8, D5): the user-only orchestrator API `create_coordinator {name, projects[]}` and `set_coordinator_projects {coordinator, projects[]}`; a coordinator record with no owner project, `coordinator_projects` as the permission, and M5's implicit coordinator row (#2450) backfilled. Touches core `orchestrator/store.rs`, `orchestrator/auth.rs`; orchestrator `db/projects.rs`, new `db/coordinators.rs`, `ops.rs`, `user_ops.rs`. Dependencies M5 (#2450) and M23 (#2448, refusal codes) are merged. Templates (M16) and the web page (M21) are deferred (D5).

## Clarifications

### Session 2026-12-18

- Q: Who is a "user" and who is refused? → A: The caller of the owner/operator user path on `/api/ws` (the path `user_ops.rs` serves). A coordinator or worker agent reaches the orchestrator through its daemon link, never through that path; any create or selection change that arrives from an agent caller is refused with a refusal code from the M23 table and changes nothing. Viewers are refused like `may_change` says. _(agent-resolved: `authz.rs`, `user_ops.rs`, `mcp/errors.rs`)_
- Q: What is "a project the user can access"? → A: A project in the user's project list (`projects.rs` `list`, the daemons and projects the user's role shows). The selection checks every named project against that list; one inaccessible or unknown project refuses the whole request and nothing is stored. _(agent-resolved)_
- Q: Template parameter? → A: Optional and ignored/stored as an opaque absent value; templates are M16. The minimal surface takes `name` and `projects[]` only. _(agent-resolved: mvp.md D5)_
- Q: What happens to the implicit coordinator (M5)? → A: It is backfilled into the coordinator table as a coordinator record named `implicit` with no owner project and an empty selection. M5's unit rows keep naming it. _(agent-resolved: plan.md M12a)_
- Q: Does the selection constrain worker creation now? → A: No. Enforcement and `project_not_assigned` are M12b. M12a stores and audits the permission only. _(agent-resolved: plan.md M12b)_
- Q: What is audited? → A: Each creation and each selection change appends an audit entry (actor = the user, action, target = coordinator, detail = the project list before and after) through the existing `AuditStore`. A refused request appends no change entry. _(agent-resolved)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A user creates a coordinator with its projects (Priority: P1)

**Why this priority**: it is the milestone; M12b, M14 and M18 read the coordinator and its permission.

**Independent Test**: in-process orchestrator test on the default SQLite store: create a coordinator, read it and its selection, restart the orchestrator, read again.

**Acceptance Scenarios**:

1. **Given** a signed-in owner who can access projects `a` and `b`, **When** the user calls `create_coordinator {name: "api", projects: ["a","b"]}`, **Then** a coordinator record exists with that name, no owner project and the selection `a`, `b`, and the answer names its id.
2. **Given** a created coordinator, **When** the orchestrator restarts on the same SQLite file, **Then** the record and its selection read back unchanged.
3. **Given** a name already used by another coordinator of the tenant, or an empty name, **When** the user creates, **Then** the request is refused and nothing is stored.
4. **Given** a store that holds M5's implicit coordinator row, **When** the orchestrator starts after this change, **Then** the implicit coordinator exists once as a coordinator record, and unit rows naming it still resolve.

### User Story 2 - Only accessible projects can be selected (Priority: P1)

**Why this priority**: the selection is the permission; it must never exceed what the user may reach.

**Independent Test**: create and change with a project the user cannot see, an unknown project, and a viewer role; each is refused and the store is unchanged.

**Acceptance Scenarios**:

1. **Given** a user who cannot access project `c`, **When** the user creates a coordinator with `c` in `projects`, **Then** the request is refused and no coordinator row exists.
2. **Given** a coordinator selecting `a`, **When** the user calls `set_coordinator_projects {coordinator, projects: ["c"]}` with `c` inaccessible, **Then** it is refused and the selection is still `a`.
3. **Given** an unknown coordinator id, **When** the user sets a selection, **Then** the request is refused as unknown and nothing changes.
4. **Given** an empty `projects` list, **When** the user creates or sets, **Then** it is accepted: a coordinator with no project may exist and use none.

### User Story 3 - A changed selection is stored and audited (Priority: P1)

**Independent Test**: set a selection twice, read the selection and the audit trail.

**Acceptance Scenarios**:

1. **Given** a coordinator selecting `a`, **When** the user sets `a`, `b`, **Then** the stored selection is `a`, `b` and an audit entry names the user, the coordinator and the before and after lists.
2. **Given** a set with the same list, **When** it is applied, **Then** it succeeds and appends no change entry (idempotent).
3. **Given** a creation, **When** it succeeds, **Then** one audit entry records it.

### User Story 4 - A coordinator or worker cannot create or change (Priority: P1)

**Independent Test**: send both requests as an agent caller and as a viewer; assert the refusal and an unchanged store.

**Acceptance Scenarios**:

1. **Given** a coordinator or worker caller, **When** it sends `create_coordinator`, **Then** it is refused with an M23 refusal code and no row is written.
2. **Given** a coordinator or worker caller, **When** it sends `set_coordinator_projects` (even for its own coordinator), **Then** it is refused and the selection is unchanged.
3. **Given** a viewer-role user, **When** it sends either request, **Then** it is refused as `forbidden`.

### Edge Cases

- Empty or whitespace name, or a name over 128 bytes: refused. Duplicate project ids in `projects`: stored once. More than 256 projects: refused.
- Concurrency (Principle II): two creates with the same name at once: exactly one succeeds, the other is refused; two sets on one coordinator both apply in some order and the stored selection is one of the two lists, never a mix.
- A selected project later removed from the registry: the selection keeps its id (M12b decides what that means); the row is not cascaded away.
- PostgreSQL: the same tables and migration exist in the PostgreSQL dialect; the store's SQL is the shared `Any` dialect (as M5).
- A stored selection row naming a coordinator that does not exist is skipped and logged; the orchestrator starts.
- Browser differences (Principle VI): none, no UI. The web page is M21; user-visible strings of that page get i18n keys there.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The store keeps a coordinator record per tenant: id, name (unique per tenant), creation time, creator; it has no owner project.
- **FR-002**: The store keeps `coordinator_projects`: the set of projects a coordinator may use. It is the only record of that permission.
- **FR-003**: `create_coordinator {name, projects[]}` on the user path creates the record and its selection in one atomic step, and answers with the coordinator's id. An optional `template` field is accepted and not interpreted.
- **FR-004**: `set_coordinator_projects {coordinator, projects[]}` replaces the selection in one atomic step; an unknown coordinator is refused.
- **FR-005**: Every named project must be in the requesting user's accessible project list; one that is not (or is unknown) refuses the whole request with no change.
- **FR-006**: Both requests are user-only: a coordinator or worker caller, and a viewer-role user, are refused (agents with an M23 refusal code, viewers with `forbidden`) and nothing is written.
- **FR-007**: A creation and a selection change that alters the list append one audit entry (actor, action, target coordinator, before and after lists); a refused request appends none; an unchanged set appends none.
- **FR-008**: M5's implicit coordinator is backfilled once as a coordinator record (`implicit`, empty selection); its unit rows are untouched; the backfill is idempotent across restarts.
- **FR-009**: Coordinator rows and selections survive an orchestrator restart on SQLite and PostgreSQL (migration in both dialects).
- **FR-010**: Input limits of the edge cases are enforced by the store, not only by the caller.
- **FR-011**: M12a does not enforce the selection on worker creation (M12b).

### Out of scope

Enforcing the selection and `project_not_assigned` (M12b); templates (M16); the web creation page and its i18n (M21); the coordinator's state area (M14); deleting or renaming a coordinator; reading coordinators through an agent-facing tool; placement (M18).

### Key Entities

- **Coordinator record**: id, tenant, name, creator, created time; no project.
- **Coordinator project**: coordinator id, project identity; the permission.

## Success Criteria *(mandatory)*

- **SC-001**: A coordinator created through the user path, with its selection, reads back identically after the orchestrator restarts on its default store, and M5's implicit coordinator exists once.
- **SC-002**: Selecting a project the user cannot access, an unknown coordinator, a duplicate name, and an over-limit input each refuse the request and leave the store unchanged, shown by tests.
- **SC-003**: A changed selection is stored and has exactly one audit entry; an unchanged one has none.
- **SC-004**: A coordinator caller, a worker caller and a viewer each get a refusal on both requests and the store and audit trail are unchanged.
- **SC-005 (e2e)**: An in-process orchestrator end-to-end test drives the real user path (`/api/ws` request through `user_ops.rs` into the SQLite store) and the agent path: it would fail without this feature because the requests would be unknown and the permission unstored. No kind-cluster scenario applies (no daemon or session is involved).
