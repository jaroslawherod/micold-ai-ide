# Quickstart: validate role rules and audit of lifecycle commands (#1738)

Prerequisites: `export PATH="$HOME/.cargo/bin:$PATH"`, `mise trust` once in the worktree.

## Unit tests (fast)

```sh
scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::authz
scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::lifecycle
```

Expect: `may_change_lifecycle` true for owner and operator, false for viewer; each command's
action, target and detail as in [contracts/lifecycle-audit.md](contracts/lifecycle-audit.md); no
target or detail contains a prompt; `lifecycle::actor` gives `user:<id>`, else `client:<role>`; an
armed `AuditGuard` dropped inside a tokio runtime leaves one `outcome_unknown` row.

## Integration tests (orchestrator over `/api/ws`)

```sh
scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_lifecycle
```

The suite (`crates/micold-daemon/tests/orchestrator/ws_lifecycle.rs`) starts an orchestrator with
a store (`Api::start_with_tokens`) and a `StaticAuthenticator` of each role, links daemon `d1`,
and checks:

| Scenario | Expected |
|---|---|
| viewer sends each of the 4 requests | `refused`/`not_permitted`; no worktree or session changes; 4 rows `outcome=refused by=role` |
| viewer names an invisible daemon | still `not_permitted` (role first, FR-004) |
| operator and owner: create worktree, start, stop session | replies as before; 3 rows `outcome=ok`, actor `user:test-user` |
| operator restarts an interrupted task | row `task.restart` with its outcome |
| operator, invisible daemon | `not_permitted`; row `by=visibility` |
| operator, third create in flight | `busy`; row `by=busy` |
| operator, unknown project | error as before; row `outcome=failed`, no `ok` row |
| create, socket closed before the daemon answers | worktree created; exactly 1 row `outcome=ok` |
| start session with a prompt | no row contains the prompt text |
| role changed operator → viewer mid-socket | next command refused |
| audit append fails (store fault) | reply and worktree/session unchanged; warn logged (FR-007) |

Read rows with `ws_upstreams::audit_rows(api.orchestrator.dir.path())`.

## Gate

`mise run gate` before pushing.

## Manual check (optional)

Run the orchestrator and web client (`docs/user-guide/orchestrator-mode.md`), sign in as a
viewer, try *New worktree*: the existing "not permitted" message shows. As owner, read the audit
log; the four actions appear with their outcome.
