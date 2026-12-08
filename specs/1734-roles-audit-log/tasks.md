# Tasks: Roles and the append-only audit log

**Input**: `specs/1734-roles-audit-log/` (spec.md, plan.md, research.md, data-model.md, contracts/audit-read.md, quickstart.md)
**Tests**: required (Constitution I): every test task precedes the code it covers and is seen failing first.
**Conventions**: `docs/user-guide/orchestrator-mode.md` is edited in several milestones; rebase on `main` between them.  daemon integration tests live in `crates/micold-daemon/tests/orchestrator/`; register a new file in that directory's `main.rs` with `mod`. Run a single test with `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- <name>`; core with `mise run test-core`. Regenerate protocol types with `mise run` schema task (description "Regenerate the client API's JSON Schema, TypeScript types"), never by hand.

## Phase 1: Setup

- [x] T001 Confirm the baseline: run `mise run test-core` and `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_auth ws_users ws_upstreams` green, and `grep -n "fn actor\|ApiOptions" crates/micold-daemon/src/orchestrator/ws.rs` to record where `actor()` and `ApiOptions` live (no file change).

## Phase 2: Foundational (blocks all stories)

- [x] T002 [P] Test first: (a) a test that the options `start_authn` builds (`crates/micold-daemon/src/orchestrator/mod.rs`) carry `audit.is_some()` (research D7), and (b) update `crates/micold-daemon/tests/client_enroll_api.rs:165` to expect the signed-in user id instead of `client:owner` (grep every test for `client:` actor assertions); and (c) in `crates/micold-daemon/tests/orchestrator/ws_audit.rs` (new, add `mod ws_audit;` to `main.rs`) add a harness helper that starts an authenticated listener with a `MemoryAuditStore` (`fail(true)` switchable, as in `ws_users.rs`) via `ApiOptions.audit`, plus a test that a signed-in user's entry actor is the user id (`actor()`), failing until T003.
- [x] T003 Add `ApiOptions.audit: Option<Arc<dyn AuditStore>>` in `crates/micold-daemon/src/orchestrator/ws.rs`, wire it in `start_authn` in `crates/micold-daemon/src/orchestrator/mod.rs`, and make `actor()` return the signed-in user id (fallback `client:<role>` only before sign-in).

## Phase 3: User Story 1 - A viewer can look but not change (P1) 🎯 MVP

**Goal**: one `authz::decide(role, Access)` runs before routing; viewer reads only; only owner reaches `SettingsWrite`.
**Independent test**: `ws_roles.rs` matrix and viewer/operator/owner scenarios pass.

- [x] T004 [P] [US1] Test first: in `crates/micold-core/src/client_api/classify.rs` tests assert `open_transcript`, `close_transcript`, `report_view` classify as `Read` (FR-012); fails until T008.
- [x] T005 [P] [US1] Test first: in the existing `crates/micold-daemon/src/orchestrator/authz.rs` (alongside the `may_*` tests) add unit tests (`#[cfg(test)]`) for `decide(role, Access)`: Viewer allows only `Read`; Operator allows `Read`,`Write`; Owner allows all; refuse reason strings (FR-001); an absent or empty role is treated as viewer.
- [x] T006 [US1] Test first: new `crates/micold-daemon/tests/orchestrator/ws_roles.rs` (add `mod ws_roles;`): a literal matrix of every `KINDS` entry x role -> expected outcome (SC-001, fails for a kind with no row, US1 scenario 5); viewer `Write` gets `refused {reason: not_permitted}`, viewer/operator `SettingsWrite` gets `error {code: forbidden}`; a recording daemon directory proves no refused request reaches a daemon and no store changes (FR-003, SC-003); viewer served `Read`, `open_transcript`, `report_view`; operator `Write` served for a visible daemon; owner everything.
- [x] T007 [US1] Implement `authz::decide` and `Outcome::{Allow, Refuse{reason}}` in the existing `crates/micold-daemon/src/orchestrator/authz.rs`, and rewrite its module doc (it says finer roles are out of scope).
- [x] T008 [US1] Reclassify `open_transcript`, `close_transcript`, `report_view` to `Read` in `crates/micold-core/src/client_api/classify.rs`.
- [x] T009 [US1] In `crates/micold-daemon/src/orchestrator/ws.rs` `request()`, call `decide` first for every request, then `refuse_drive` for `Write`; re-express `may_write_settings`, `may_manage_enrollment`, `may_manage_users` (in `authz.rs`) through `decide` (kept as defence in depth). Make T005 and T006 pass.
- [x] T010 [US1] User guide: document the viewer/operator/owner rules and refusal replies in `docs/user-guide/orchestrator-mode.md`.

**Checkpoint**: M1 (with T001-T003).

## Phase 4: User Story 2 - Every changing action leaves one audit entry (P1)

**Goal**: the gate writes one entry before every allowed changing request (fail closed) and one per refusal; no typed text; no duplicates for self-audited kinds.
**Independent test**: `ws_audit.rs` passes with `MemoryAuditStore`.

### Gate for Gate kinds

- [ ] T011 [P] [US2] Test first: in `crates/micold-core/src/client_api/classify.rs` tests, an exhaustive `audit_policy(&ClientRequest) -> AuditPolicy` check walking `KINDS` against the literal table in data-model.md ("Audit policy by kind"); fails for a kind absent from it (`list_audit_log` is expected absent from `KINDS` until T025, which adds it to the literal's check).
- [ ] T012 [P] [US2] Test first: in `crates/micold-core/src/client_api/messages.rs` tests, `RequestBody::target()` precedence: session id; else token, upstream or project name; else project/task id; else daemon id; else empty string (data-model.md).
- [ ] T013 [US2] Test first: in `crates/micold-daemon/tests/orchestrator/ws_audit.rs`: one request of each `Gate` kind family writes exactly one entry `{actor: user id, action: kind, target, detail: "allowed"}` before it runs (SC-002); a refused request writes one entry with the refusal reason (also for `SelfAudited` kinds); `send_prompt`, `terminal_input`, permission-answer text and tokens never appear in any entry (scan for the typed strings, FR-005); `terminal_input`/`terminal_resize` write none; `list_*`/`get_*` write none; with `fail(true)` an allowed `Gate` kind replies `error {code: internal}` and does not run, while `close_terminal` proceeds with the failure logged; an allowed action that later fails gets no second entry; a `Write` for a daemon the user cannot see (`refuse_drive`) writes one refusal entry; with `fail(true)` reads are still served.
- [ ] T014 [US2] Implement `AuditPolicy {Gate, SelfAudited, Silent}` and exhaustive `audit_policy()` in `crates/micold-core/src/client_api/classify.rs`, and `RequestBody::target()` in `crates/micold-core/src/client_api/messages.rs`, per data-model.md.
- [ ] T015 [US2] Implement the audit gate in `crates/micold-daemon/src/orchestrator/ws.rs` `request()`: after `decide`, append on a blocking thread (`detail` from policy/refusal code only, never the body); on `Err` reply `error {code: internal}` and skip the action (`close_terminal` exempt). The gate skips `SelfAudited` kinds when allowed (they keep their own single entry meanwhile) and audits every refusal, including the `refuse_drive` visibility refusal. Make T013 pass for `Gate` kinds.

### Token, upstream and project kinds (the #2126 tests and docs)

- [ ] T016 [US2] Update the #2126 tests first: in `crates/micold-daemon/tests/orchestrator/ws_upstreams.rs`, `github_tokens.rs`, `ws_session_token.rs` (and `crates/micold-daemon/tests/config_reload.rs` if it asserts `token.*`/`upstream.*`/`project.*` rows), and the `#[cfg(test)]` modules of `tokens.rs` (REMOVED/MAPPED assertions near lines 502-622), `upstreams.rs`, `projects.rs`: replace assertions on inner `token.*`, `upstream.*`, `project.*` rows by one gate entry per request (`action = kind`, `target` = token, upstream or project name); keep the `HANDED` row assertions. Fails until T017.
- [ ] T017 [US2] Remove the request-driven inner audit appends (not `HANDED`) from `crates/micold-daemon/src/orchestrator/tokens.rs`, `upstreams.rs`, `projects.rs`; the affected-projects detail of `REMOVED`/`MAPPED` is an accepted loss (research D2).
- [ ] T018 [US2] User guide: replace the `upstream.added/replaced/removed/mapped` and `token.*` wording in `docs/user-guide/orchestrator-mode.md` (around the audit trail paragraph) and any in `docs/user-guide/remote-daemons.md`/`orchestrator-storage.md` with the gate's one entry per change (`action` is the request kind); keep `upstream.handed`.

### Self-audited kinds (FR-006 for the other 7)

- [ ] T019 [US2] Test first: in `ws_audit.rs`, for each of `invite_create`, `user_set_role`, `user_remove`, `identity_unlink`, `create_enrollment_token`, `revoke_enrollment_token`, `revoke_daemon`: exactly one entry (no gate duplicate), and with `fail(true)` the change does not take effect (store unchanged); a role refusal writes the gate's refusal entry. Record which kinds fail it today.
- [ ] T020 [US2] Reorder any kind T019 shows appending after its change so the append happens before it and fails closed: `crates/micold-daemon/src/orchestrator/user_ops.rs` and `enroll_api.rs` (locate with `grep -n "audit" crates/micold-daemon/src/orchestrator/{user_ops,enroll_api}.rs`); (the gate already skips them, T015).
- [ ] T021 [US2] User guide: document what an entry holds (actor, action, target, detail, never typed text) and the fail-closed behaviour in `docs/user-guide/orchestrator-mode.md`.

**Checkpoint**: M2 (T011-T018, T021) and M3 (T019, T020).

## Phase 5: User Story 3 - The owner reads the audit log (P2)

**Goal**: owner-only `list_audit_log` pages the log newest first.
**Independent test**: `ws_audit_read.rs` passes.

- [ ] T022 [P] [US3] Test first: core unit test in `crates/micold-core/src/orchestrator/audit.rs` for `AuditStore::by_actor(actor, limit, before)` paging by `seq` newest first on `MemoryAuditStore`; and a Postgres/SQLite store test for `SqlAuditStore` in `crates/micold-daemon/tests/orchestrator/` store suite location (grep `store_suite`).
- [ ] T023 [US3] Test first: also add the `list_audit_log` row (owner allowed; operator/viewer `forbidden`) to the `ws_roles.rs` matrix; new `crates/micold-daemon/tests/orchestrator/ws_audit_read.rs` (add `mod`): limit honoured and capped at 200 (default 50), newest first, `next` cursor equals the smallest `seq` returned or null, `before` returns smaller `seq` only, `actor` filter exact, empty log -> `{"entries":[],"next":null}`, operator/viewer get `error {code: forbidden}` and no entry content (a refusal entry is written), no audit store -> `refused {reason: "unsupported"}` (contracts/audit-read.md). `limit` clamped to 1..=200.
- [ ] T024 [US3] Add `before: Option<i64>` to `AuditStore::by_actor` and `MemoryAuditStore` in `crates/micold-core/src/orchestrator/audit.rs` and `crates/micold-daemon/src/orchestrator/db/audit.rs`; fix callers.
- [ ] T025 [US3] Add `RequestBody::ListAuditLog {limit?, before?, actor?}`, `ServerBody::AuditPage {entries, next}`, `AuditRow` in `crates/micold-core/src/client_api/messages.rs`; classify `list_audit_log` as `SettingsWrite`, `Silent` policy (refusal audited), in `classify.rs`.
- [ ] T026 [US3] Handler for `list_audit_log` in `crates/micold-daemon/src/orchestrator/ws.rs` per D3 (default 50, cap 200, `unsupported` without store). Make T022, T023 pass.
- [ ] T027 [US3] Regenerate the JSON Schema and `packages/protocol` types with the schema mise task, commit the output, and check `-- --check` is clean (`pnpm --filter @micold/protocol typecheck`).
- [ ] T028 [US3] User guide: document `list_audit_log` (owner only, paging, filter) in `docs/user-guide/orchestrator-mode.md`.

## Phase 6: User Story 4 - Role changes and expiry on open sockets (P2)

**Goal**: acceptance tests for FR-010; the behaviour already works (`revalidate`, 1 s ticker), so a red test is a bug to fix.
**Independent test**: new tests in `ws_auth.rs` pass.

- [ ] T029 [US4] Tests in `crates/micold-daemon/tests/orchestrator/ws_auth.rs`: (a) an open operator socket, owner downgrades the user to viewer, the next `Write` on that socket and on a second socket of the same user is refused with no reconnect, repeated (SC-004); (b) a socket whose token expires (`auth.expire_at`) closes with the authentication close code within 5 s and no later request is served (SC-005); (c) removing the user closes the socket; (d) a downgrade racing a request: the request already past `decide` completes, the next is refused (documented semantics). Expect green; fix `revalidate` in `crates/micold-daemon/src/orchestrator/ws.rs` if any fails.
- [ ] T030 [US4] User guide: state that a role change applies on the next message and expiry closes the socket, in `docs/user-guide/orchestrator-mode.md`.

## Phase 7: User Story 5 - The audit table cannot be altered by the application (P3)

**Goal**: triggers are the guarantee, no UPDATE/DELETE in the application, documented operator revoke tested on a second role.
**Independent test**: Postgres-gated `store_suite` test and the grep guard.

- [ ] T031 [P] [US5] Test: a unit test greps `crates/micold-daemon/src/orchestrator/db/audit.rs` and asserts no `UPDATE`/`DELETE` SQL statement (FR-007); a Postgres-gated test in `crates/micold-daemon/tests/` `store_suite` (grep `store_suite.rs`) asserts UPDATE, DELETE, TRUNCATE on `audit_log` are refused, then creates a second role, applies exactly the SQL given in the storage guide (`GRANT SELECT, INSERT ON audit_log`, `GRANT USAGE` on its sequence, `REVOKE UPDATE, DELETE, TRUNCATE ON audit_log FROM <role>`) and asserts the refusal is by privilege. Skips without a Postgres server.
- [ ] T032 [US5] User guide: in `docs/user-guide/orchestrator-storage.md` document the operator SQL (same text as T031) and that without a separate role the triggers are the guarantee.
- [ ] T033 [P] [US5] Test and doc for FR-011: a core unit test in `crates/micold-core/src/orchestrator/audit.rs` appends an entry with actor `session:<id>`; document the convention in the module comment and in `docs/user-guide/orchestrator-mode.md`.

## Dependencies

- T002-T003 before T013; US1 (T004-T010) before US2 (the gate runs after `decide`).
- T014 before T015; T015 before T017 (the gate replaces the inner appends); T016 before T017; T019 before T020 and after T015.
- US3 needs T003 and T015's gate (refusals audited); T025 before T027.
- US4 and US5 are independent of US2/US3 apart from M1.
- `[P]` tasks touch disjoint files from their neighbours.

## Implementation Strategy

MVP is M1 (roles). Then the gate (M2), self-audited kinds (M3), audit read (M4), socket acceptance (M5), Postgres docs and MCP convention (M6). Quickstart steps 1-4 are the close unit's job; no code changes there.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Role decision for every request 🎯 MVP

- **Tasks**: T001–T010 (includes the foundational T002, T003)
- **Deliverable**: a viewer's change requests are refused with no daemon reached and no store change, the operator and owner rules hold, and a new request kind without a role outcome fails the tests.
- **Satisfies**: US1 acceptance scenarios 1 (refusal and no daemon/store change; its audit entry is M2), 2–5; FR-001, FR-002, FR-003 (refusal entry in M2), FR-012; SC-001
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_roles` and `--test client_enroll_api`, and `mise run test-core`
- **Depends on**: —
- **Tier**: full

### M2 — One audit entry before every changing action

- **Tasks**: T011–T018, T021
- **Deliverable**: every allowed `Gate` change and every refusal writes one entry (actor user id, kind, target, no typed text) before it runs, failing closed; token, upstream and project changes leave the gate entry in place of the old inner rows.
- **Satisfies**: US2 acceptance scenarios 1–3, 5 (Gate kinds); FR-004, FR-005, FR-006; SC-002, SC-003
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_audit ws_upstreams github_tokens ws_session_token`, and `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::`
- **Depends on**: M1
- **Tier**: full

### M3 — Self-audited kinds append before the change

- **Tasks**: T019, T020
- **Deliverable**: invite, role change, removal, identity unlink, enrollment and daemon revoke each write exactly one entry before their change takes effect and fail closed.
- **Satisfies**: US2 acceptance scenario 4; FR-006
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_audit`
- **Depends on**: M2
- **Tier**: full

### M4 — The owner reads the audit log

- **Tasks**: T022–T028
- **Deliverable**: the owner pages the audit log with `list_audit_log` (newest first, cap, actor filter); others are refused; protocol types regenerated.
- **Satisfies**: US3 acceptance scenarios 1–4; FR-008; SC-006
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_audit_read ws_roles`, and the schema task `-- --check`
- **Depends on**: M2
- **Tier**: full

### M5 — Downgrade and expiry on open sockets

- **Tasks**: T029, T030
- **Deliverable**: acceptance tests prove a downgrade applies on the next message on every socket and an expired token closes the socket within 5 s.
- **Satisfies**: US4 acceptance scenarios 1–3; FR-010; SC-004, SC-005
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_auth`
- **Depends on**: M1
- **Tier**: full

### M6 — Append-only guarantee and MCP actor convention

- **Tasks**: T031–T033
- **Deliverable**: the storage guide gives the operator revoke SQL, a Postgres-gated test proves it, a grep guard proves the application has no UPDATE/DELETE on `audit_log`, and the `session:<id>` actor is tested.
- **Satisfies**: US5 acceptance scenarios 1–2; FR-007, FR-009, FR-011; SC-007
- **Verify**: `mise run test-core` and the Postgres-gated `store_suite` test (skips without a server)
- **Depends on**: M1
- **Tier**: full
