# Quickstart validation
1. `mise run test-core` — resolver table passes.
2. `scripts/build-lock.sh cargo test -p micold-daemon --test structured_default --test mcp_session_parameters --test one_session_per_worktree` — omitted ⇒ Structured + Auto; `false` ⇒ Terminal.
3. `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_structured` — client API and dispatch.
4. `MICOLD_E2E_SUITES=tokens scripts/e2e-kind.sh` (runs `tokens::mcp_structured`) — MCP create_session/create_worktree on the real kind stack.
5. `cd apps/client && npx playwright test e2e/structured-default.spec.ts` — dialog, FAB, shortcut, issue worktree; no checkbox; `pl` locale.
6. `mise run gate` locally; `scripts/gate.sh` in a cloud session.

## Results (close unit, 2026-12-07, cloud: no mise, no kind, no node_modules)

1. Core resolver: `cargo test -p micold-core` `resolve_new_kind`, `plain::`, `structured_flag` green (tdd-verify run).
2. Daemon `structured_default`, `mcp_session_parameters`, `one_session_per_worktree`, `restore_keeps_kind` green (tdd-verify run).
3. `orchestrator ws_structured` green (tdd-verify run).
4. Kind: not runnable here; green in CI on PR #2230 head eab2292 — [orchestrator e2e on kind](https://github.com/jaroslawherod/micold-ai-ide/actions/runs/47781583685/job/146501889183), [local stack on kind](https://github.com/jaroslawherod/micold-ai-ide/actions/runs/47781583685/job/146501889165).
5. Playwright: not runnable here (no node_modules); `stack/structured-default.spec.ts` ran green in M1 (ledger D18) and in CI.
6. Gate: fmt and clippy green on M2 (`scripts/gate.sh`); this PR is specs-only.
