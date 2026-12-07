# Quickstart validation
1. `mise run test-core` — resolver table passes.
2. `scripts/build-lock.sh cargo test -p micold-daemon --test structured_default --test mcp_session_parameters --test one_session_per_worktree` — omitted ⇒ Structured + Auto; `false` ⇒ Terminal.
3. `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_structured` — client API and dispatch.
4. `MICOLD_E2E_SUITES=tokens scripts/e2e-kind.sh` (runs `tokens::mcp_structured`) — MCP create_session/create_worktree on the real kind stack.
5. `cd apps/client && npx playwright test e2e/structured-default.spec.ts` — dialog, FAB, shortcut, issue worktree; no checkbox; `pl` locale.
6. `mise run gate` locally; `scripts/gate.sh` in a cloud session.
