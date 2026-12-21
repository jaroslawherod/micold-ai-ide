# Implementation Plan: Roles and the append-only audit log

**Branch**: `feat/1734_triage-roles-audit-log` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1734-roles-audit-log/spec.md` (issue #1734, epic #1722 M3).

## Summary

Add one authorization decision `authz::decide(role, Access)` that `ws.rs` calls for every request
before routing, so a viewer cannot change anything and only the owner reaches `SettingsWrite`,
user-management and the new audit read. A gate in the same place appends one audit entry before
every allowed changing action (fail closed) and one for every refusal; entries are per user id and
never carry typed text. A new request `list_audit_log` (owner only) pages the log newest first. The
Postgres runtime role loses UPDATE, DELETE and TRUNCATE when a separate runtime role is
configured. Downgrade-on-next-message and expiry-close already work (`revalidate`); this feature
proves them against the acceptance list.

## Technical Context

**Language/Version**: Rust stable (mise); generated TypeScript types in `packages/protocol`.

**Primary Dependencies**: existing: `tokio`, `tokio-tungstenite`, `sqlx` (Any driver), `schemars`. No new crate.

**Storage**: `audit_log` (SQLite local, PostgreSQL network), already append-only by triggers (#1948).
No schema change; the Postgres privilege step is documented SQL.

**Testing**: `cargo test`: core unit (`micold-core`), daemon integration (`crates/micold-daemon/tests/orchestrator/ws_*.rs`), Postgres-gated store tests (`store_suite.rs`).

**Target Platform**: Linux orchestrator; server-side only.

**Project Type**: Rust workspace (core + daemon/orchestrator) plus generated protocol package.

**Performance Goals**: one extra store insert per changing request; socket close within 5 s of expiry (already: 1 s ticker).

**Constraints**: fail closed on audit failure; no typed text in entries; no new HTTP endpoint.

**Scale/Scope**: one tenant; audit page cap 200.

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-first | PASS. Tests listed per requirement in *Test strategy*; tasks put each failing test before its code. |
| II. Multi-session | PASS. Entries name a session id as target; no per-session state added. |
| III. Worktree | PASS. Not touched; `create_worktree` is only audited. |
| IV. Local-first | PASS. Uses `audit_log` in SQLite as in Postgres; the revoke is documented operator SQL for Postgres only; nothing is added for SQLite. |
| V. TS + RN client, Rust core | PASS. New request goes in Rust `RequestBody`; TS types regenerated (`mise run` schema task), not hand-written. |
| VI. Linux / browsers | PASS. Server-side; no browser difference. |
| VII. Documentation | PASS. `docs/user-guide/orchestrator-mode.md` (roles, audit read) and `docs/user-guide/orchestrator-storage.md` (trigger fallback, runtime role). |
| VIII. Reusable UI | PASS, n/a. No UI (out of scope). |

Post-design re-check: unchanged, no violation. Complexity Tracking: none.

## Project Structure

```text
specs/1734-roles-audit-log/
  spec.md plan.md research.md data-model.md quickstart.md
  contracts/audit-read.md
crates/micold-core/src/client_api/classify.rs     # reclassify 3 kinds; AuditPolicy table; owner-read kinds
crates/micold-core/src/client_api/messages.rs     # RequestBody::ListAuditLog, ServerBody::AuditPage, AuditRow; target()
crates/micold-core/src/orchestrator/audit.rs      # by_actor gains `before`; MemoryAuditStore
crates/micold-daemon/src/orchestrator/authz.rs    # decide(role, Access) -> Outcome (new)
crates/micold-daemon/src/orchestrator/ws.rs       # gate in request(); actor(); list_audit_log handler; ApiOptions.audit
crates/micold-daemon/src/orchestrator/db/audit.rs # by_actor before
crates/micold-daemon/src/orchestrator/{tokens,upstreams,projects}.rs # drop inner audit appends
crates/micold-daemon/src/orchestrator/mod.rs      # start_authn wires options.audit
packages/protocol/                                # regenerated
docs/user-guide/orchestrator-mode.md, orchestrator-storage.md
```

## Design

### D1 Role outcome in one place (FR-001, FR-002, FR-003, FR-012)

`authz::decide(role, Access) -> Outcome::{Allow, Refuse(reason)}`: Viewer allows `Read`; Operator
allows `Read` and `Write`; Owner allows all; `SettingsWrite` is the owner-only class (settings,
enrollment, users, and `list_audit_log`, as `list_enrollment_tokens` already is). `ws::request`
calls it first, then `refuse_drive` (visibility) for `Write`. The existing handler guards
(`may_write_settings`, `may_manage_enrollment`, `may_manage_users`) stay as defence in depth and
are re-expressed through `decide`. A role-refusal replies `error {code: forbidden}` for
`SettingsWrite` (as today) and `refused {reason: not_permitted}` for `Write`, naming no data.
`classify` reclassifies `open_transcript`, `close_transcript`, `report_view` to `Read` (FR-012).
A test iterates `KINDS` x roles against a literal matrix (SC-001); a new kind does not compile
without a `classify` arm, and the matrix test fails without a row.

### D2 Audit gate (FR-004, FR-005, FR-006)

One rule: **the gate writes the one entry of every allowed changing request, before it runs**, and
one entry for every refusal. `classify.rs` gains an exhaustive `audit_policy(&ClientRequest) ->
AuditPolicy` with three variants (the full per-kind table is in [data-model.md](data-model.md)):

- `Gate`: the gate writes the entry (every `Write` and `SettingsWrite` kind except the next two,
  `open_terminal` and `close_terminal` included).
- `SelfAudited`: the kinds whose operation writes a semantic entry the gate must not duplicate
  (US2 scenario 4): `invite_create`, `user_set_role`, `user_remove`, `identity_unlink`,
  `create_enrollment_token`, `revoke_enrollment_token`, `revoke_daemon`. A refusal of these by role
  still writes the gate's refusal entry (the operation never ran). A task verifies each of these
  appends before its change takes effect and fails closed; any that appends after is reordered
  (user_ops, enroll_api), so FR-006 holds for them too.
- `Silent`: nothing written: every `Read`, the owner-only reads (`list_enrollment_tokens`,
  `list_audit_log`; a refusal still writes one entry), and the terminal frames `terminal_input`,
  `terminal_resize` (FR-004 exception).

The token, upstream-credential and project-registry kinds (`add/replace/remove_github_token`,
`set_github_token(s)`, `map_project_token`, the upstream kinds, `update_project`) are `Gate`, not
self-audited: their inner `token.*`, `upstream.*` and `project.*` appends in `tokens.rs`,
`upstreams.rs`, `projects.rs` run after the change and skip no-ops and failures, so they could not
meet FR-006 or "exactly one". Those inner appends are removed and the gate entry replaces them;
`RequestBody::target()` names the token, project or upstream. Rows that are not request-driven
(`HANDED` in `upstreams.rs` and `projects.rs`) stay. The affected-projects detail of the old
`REMOVED`/`MAPPED` rows is an accepted loss (research D2); tasks update the #2126 token and
upstream audit tests and the docs that mention `token.*`/`upstream.*` rows. `target()` precedence
is defined once in data-model.md.

Entry: `action = <kind>` (research D2 records why not dotted names), `target = RequestBody::target()`
(precedence in data-model.md), `actor = user id`
(`actor()` returns the signed-in user id, falling back to `client:<role>` only before sign-in),
`detail = "allowed"` or the refusal reason, built from the policy and refusal code, never from the
request body. The append runs on a blocking thread (`AuditStore` is sync); an `Err` replies
`error {code: internal}` and the action does not run; `close_terminal` is exempt from fail-closed
(a failed append is logged and the close proceeds). An allowed action that later fails is not given
a second entry.

### D3 Audit read (FR-008)

`RequestBody::ListAuditLog {limit?, before?, actor?}` classified `SettingsWrite`; reply
`ServerBody::AuditPage {entries, next}`. Default limit 50, cap 200 server-side. `AuditStore::by_actor`
gains `before: Option<i64>` so both filters page by `seq`. Handler: `ApiOptions.audit:
Option<Arc<dyn AuditStore>>` (wired in `start_authn`); without one the request is refused
`unsupported`. Contract: [contracts/audit-read.md](contracts/audit-read.md).

### D4 Append-only for the application role (FR-007, FR-009)

Triggers stay the guarantee. `SqlAuditStore` has no UPDATE/DELETE statement (test greps the
module). The orchestrator opens one pool from one URL (`db::StoreHandle::open_postgres`) and
migrates and runs on it, so it has no separate runtime role of its own to revoke from, and this
feature adds no orchestrator setting. FR-009's revoke is therefore an operator step for deployments
that run the orchestrator as a role other than the table owner: `docs/user-guide/orchestrator-storage.md`
gives the SQL (`GRANT SELECT, INSERT ON audit_log`, `GRANT USAGE` on its sequence, the privileges
the other tables need, `REVOKE UPDATE, DELETE, TRUNCATE ON audit_log FROM <role>`) and states that
without it the triggers are the guarantee. A Postgres-gated test creates a second role, applies
exactly that documented SQL and asserts UPDATE, DELETE, TRUNCATE are refused by privilege.

### D5 Open sockets (FR-010)

No code change expected: `revalidate` re-reads the role per message and the 1 s ticker closes on
expiry/removal. This feature adds the acceptance tests (multi-socket downgrade, expiry close
within 5 s with no later request served) and fixes whatever they reveal.

### D6 MCP actor convention (FR-011)

Documented in `audit.rs` and the user guide: actor `session:<id>`; a unit test appends one with
that actor. No MCP code path.

## Requirement map

| Req | Where |
|---|---|
| FR-001, FR-002, FR-003, FR-012 | D1 |
| FR-004, FR-005, FR-006 | D2 |
| FR-007, FR-009 | D4 (docs SQL, tested) |
| FR-008 | D3 |
| FR-010 | D5 |
| FR-011 | D6 |

## Test strategy

| Requirement | Layer |
|---|---|
| FR-001/002 matrix, FR-012, new-kind guard | core unit (`classify`), daemon unit (`authz::decide`) |
| FR-003 refusal reaches no daemon, no store change but one entry | daemon integration `ws_roles.rs` with a recording directory |
| FR-004/005/006 one entry per action, no typed text, fail closed, terminal exceptions, no duplicates for self-audited kinds | daemon integration `ws_audit.rs` with `MemoryAuditStore` (`fail(true)`) |
| FR-008 paging, filter, cap, owner only, empty | daemon integration `ws_audit_read.rs`; core unit for `by_actor(before)` |
| FR-007/009 | Postgres-gated test in `store_suite.rs` (UPDATE/DELETE/TRUNCATE refused; revoke with a second role); unit grep guard |
| FR-010 | extends `ws_auth.rs` (downgrade across sockets, expiry <= 5 s) |
| FR-011 | core unit |
| Docs (VII) | docs build in CI |
| Geometry gates / quickstart visual pass | n/a, no UI |

## Complexity Tracking

None.
