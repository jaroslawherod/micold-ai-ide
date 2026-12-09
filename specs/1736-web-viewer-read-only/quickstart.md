# Quickstart: verify viewer read-only (#1736)

Prerequisites: `mise trust`, `pnpm install`, the e2e stack as in `docs/user-guide/web-client.md`.

## A. Automated

```sh
mise run api-types -- --check                                   # generated types include auth_ok, role_changed
mise run test-core                                              # classify: Follow set exact
scripts/build-lock.sh cargo test -p micold-daemon authz         # may_change per role
scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_viewer   # FR-006..009, SC-002, SC-004 server
pnpm --filter @micold/protocol test -- caller                   # caller observable, mock default (jest project protocol)
pnpm --filter @micold/client test -- readOnly                   # FR-003..005 per call site
pnpm --filter @micold/client exec playwright test -c playwright.stack.config.ts viewer   # FR-010, SC-001, SC-004
```

Expected: all pass; the existing `composer*.spec.ts` and `structured.spec.ts` pass unmodified
(SC-003).

## B. Manual pass (all three browsers)

1. Start the stack, sign in as owner by the local link, start a structured session, send a prompt.
2. In a private window, sign in with a viewer invite (`invite_create` role `viewer`). Open the same
   session: the transcript is visible and updates live; there is no composer, effort or mode chip,
   no end or rename, no allow/deny on a permission card; the terminal pane shows the read-only
   notice; the sidebar offers no new session, worktree, project or setup action; Alt+N does
   nothing; Settings shows the read-only notice.
3. As owner, `user_set_role` the viewer to `operator`. Within 5 s the viewer's window shows the
   composer and actions without a reload. Set it back to `viewer`: they vanish.
4. Repeat 2 in Firefox and Safari (WebKit).
