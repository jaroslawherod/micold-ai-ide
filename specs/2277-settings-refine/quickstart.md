# Quickstart: Refine Settings

## A. Automated

Cloud units have no `mise`: use the scripts directly.

- Core and orchestrator: `scripts/build-lock.sh cargo test -p micold-core prompt_template` and
  `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_registry_sync` (also
  `ws_project_prompt`, `ws_project_delete`).
- Types: `scripts/api-types.sh` then `scripts/api-types.sh -- --check`.
- Client: `pnpm --filter @micold/client typecheck lint test`; Playwright:
  `pnpm --filter @micold/client web:export:mock && pnpm --filter @micold/client e2e` (Chromium,
  Firefox, WebKit; `playwright install chromium firefox webkit` first).
- kind: `MICOLD_E2E_SUITES=tokens scripts/e2e-kind.sh` (needs docker or podman; CI runs it).
- Before pushing: `scripts/gate.sh` (the steps of `mise run gate`: fmt, clippy, test, shell suites).

## B. Visual and manual pass (Chromium reference)

1. `mise run local-stack`; add a project in the sidebar; open Settings: it is listed; forget it: gone
   within 5 s. Add the same repository from a second daemon: one card, two placements.
2. Settings is full window, no sidebar; Back returns to the page you came from; light and dark.
3. 360 px: cards stack, the section index is a row under the bar; no horizontal scroll.
4. A project card: each group has a title and a boundary; save one group with a bad value, the
   others keep their edits.
5. Set a default prompt; start a new session in that project: prefilled. Clear it: the daemon's.
6. Add an MCP server with a token: shown saved, no value anywhere; start a session, its
   environment holds no token (`env`), its tool call reaches the server (relay).
7. Forget the project, then delete its entry: the confirmation names the credentials; after it
   they are gone from Tokens.

Known residual (research R2): a stateful daemon whose last project was forgotten locally while the
orchestrator was down keeps one placement until forgotten or deleted from Settings.
