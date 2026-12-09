# Quickstart: validating #1953

## Prerequisites

`mise trust`; `pnpm install`; a local stack: `scripts/local-stack.sh` (orchestrator, daemon with the
demo seed, fake IdP, web export), as the `client-e2e-stack` mise task does.

## A. Automated

1. `mise run test-core` : store reads, chains, token `sid`, daemon `ClaudeAuth` parsing.
2. `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_admin` : socket
   operations and role refusals (new `ws_admin.rs` beside `ws_users.rs`).
3. `pnpm --filter @micold/protocol test` : protocol types, vectors, mock contract.
4. `pnpm --filter @micold/client test settings` : each screen against the mock.
5. Schema freshness: `mise run api-types -- --check`.
6. `mise run gate` before pushing.

## B. Visual pass (browsers and layout)

With the stack running, in Chromium, Firefox and WebKit (Playwright `client-e2e-stack`):
1. Sign in as the bootstrap owner; Settings shows Users, Audit, Account (browsers, identities).
2. Invite `a@example.com` as operator; the link shows once with a copy control; reload: the invite
   is listed open, no token. Redeem it from a second browser context; it lists redeemed.
3. Change that user to viewer, then remove them; the second context's refresh fails and its socket
   closes within 5 s.
4. Sign in from two contexts as the owner; sign the second out from the first; the first stays in.
5. Link Google from Account; unlink GitHub; unlinking the last one shows the refusal sentence.
6. Audit shows the above, newest first; page past 50 entries (seed 120): no repeat, no gap.
7. Daemons: with the Claude CLI stubbed (a `claude` script on the daemon `PATH` printing signed
   in / out), the row shows each state; set an API key file: "API key / provider credential";
   stop the daemon: "unknown". "Refresh" re-asks.
8. Below 600 px: lists stack as cards, dialogs fit. Deny clipboard permission: the link shows
   selected for manual copy.
9. Sign in as viewer: no Users or Audit entry; a deep link shows the not-allowed state.

## C. Documentation

`docs/user-guide/web-client.md` and `orchestrator-mode.md` describe each screen; the docs build
and `scripts/check-user-guide-updated.sh` pass.
