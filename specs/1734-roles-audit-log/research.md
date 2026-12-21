# Research: roles and audit log

## D1 Where the role check lives
- Decision: `authz::decide(role, Access)` called first in `ws::request`; handler guards stay.
- Rationale: one table (FR-002); `classify` already exhaustive and schema-checked.
- Rejected: per-kind role lists (drift, the failure FR-002 forbids); middleware on the socket loop (cannot see classification without parsing, which `request` already does).

## D2 One entry per changing action, and when
- Decision: the gate writes one entry before every allowed changing request (detail `allowed`) and one per refusal. Only seven kinds (users, enrollment, daemon revoke) stay self-audited, because their semantic rows (role invited, token created) are the entry; tasks verify they append before the change and reorder if not.
- Token, upstream and project-registry kinds move to the gate and lose their inner appends: those ran after the change and skipped failures and no-ops (`tokens.rs:258`, `:327`), so keeping them as the entry breaks FR-006 and "exactly one", and keeping both gives two entries. Rejected: making `TokenService::audit` fallible and moving it earlier in three services (spreads the gate over three stores, and still skips no-ops unevenly).
- Accepted regression: the removed `token.removed`/`upstream.removed`/`upstream.mapped` rows carried the affected projects in `detail`; the gate entry carries only the name. Rejected: keeping both (two entries per action). Non-request-driven rows (`HANDED`) stay.
- Interpretation: US2 scenario 1 says `ok` "or the failure reason" while FR-006 requires the entry before the action. The failure reason covers refusals; an allowed action that later fails gets no second entry (it would break "exactly one" and append-only). Not a requirement change.
- Interpretation: `list_enrollment_tokens` and `list_audit_log` are owner-only reads in the `SettingsWrite` class (FR-002), so not changing actions: allowed ones write nothing, refused ones write the refusal entry.
- Action names: the request kind (`send_prompt`), not dotted names. Existing entries (`user.invite`, `token.added`) keep theirs where they stay; an actor page mixes both. Rejected: a kind-to-dotted-name map (a second table that drifts from `KINDS`).
- Rejected: record after the action (violates FR-006); a second "outcome" entry; auditing every `terminal_input`.
- Typed text: detail comes from policy and refusal code only; bodies are never formatted into it.

## D3 Audit read API
- Decision: a new `list_audit_log` request on `/api/ws`, class `SettingsWrite`; `before` cursor on `seq`; cap 200, default 50; `by_actor` gains `before`.
- Rejected: an HTTP endpoint (outside the classification table, spec Assumptions); offset paging (unstable on an appending log).

## D4 Revoke on Postgres
- Decision: documented operator SQL plus a gated test that runs that SQL with a second role; no orchestrator setting, no numbered migration.
- Rationale: the orchestrator migrates and runs on one pool from one URL (`open_postgres`), so it has no distinct runtime role to revoke from; a migration cannot know a role's name, and revoking from the owner is a no-op. The clarified FR-009 makes the triggers the guarantee otherwise.
- Rejected: a `database.runtime_role` setting (revokes from a role the orchestrator does not run as); a separate `migrate_url` connection (a deployment change far beyond this issue); `REVOKE ... FROM PUBLIC` in a migration (breaks single-role deployments).

## D5 Failure of the audit store
- Decision: fail closed for allowed `Gate` kinds (internal error, nothing runs); reads unaffected; `close_terminal` exempt.
- Rejected: fail open with a log line (violates FR-006).

## D6 Actor
- Decision: signed-in user id for every entry this socket writes (`actor()`), `session:<id>` reserved for MCP.
- Rejected: keeping `client:<role>` (cannot say who).

## D7 Missing audit store on a listener
- Decision: `ApiOptions.audit = None` skips the gate append (listeners without one refuse every socket anyway: `DenyAll`); production wiring sets it in `start_authn`, and a test asserts the production options carry one.
- Rejected: making the field mandatory (churns every test listener).
