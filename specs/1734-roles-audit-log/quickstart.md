# Quickstart: validating roles and the audit log

Prerequisites: `export PATH="$HOME/.cargo/bin:$PATH"`, `mise trust`.

1. `mise run test-core` - role matrix, audit policy, `by_actor(before)`, MCP actor.
2. `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator -- ws_roles ws_audit ws_auth` - the scenarios of spec User Stories 1 to 4 end to end on a loopback socket.
3. Postgres (when a server is available): the Postgres-gated `store_suite` test refuses UPDATE, DELETE and TRUNCATE on `audit_log`; after the documented REVOKE SQL on a second role, it is refused by privilege.
4. `mise run gate` before pushing.

Manual check (optional): sign in as viewer, send `send_prompt`; expect `refused not_permitted`; as owner send `list_audit_log` and see the refusal entry with the viewer's user id and no prompt text. There is no UI, so no browser pass.
