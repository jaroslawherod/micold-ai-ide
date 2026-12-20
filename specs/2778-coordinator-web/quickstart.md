# Quickstart: verify the coordinator in the web client

## A. Automated, per milestone

Use `mise run` tasks; do not call `cargo` directly (`mise tasks` lists them).

| Milestone | Fast loop | Gate |
|---|---|---|
| M1 | `mise run check`; `mise run test-core`; `pnpm --filter @micold/client test` | `mise run client-e2e-stack` (picks `coordinators.spec.ts`; all three engines in CI) |
| M2 | `mise run test-core` | `MICOLD_E2E_SUITES=coordinator mise run e2e-kind`; `mise run client-e2e-stack` |
| M3 | `mise run test-core`; targeted `scripts/build-lock.sh cargo test -p micold-daemon <name>` for the store | `MICOLD_E2E_SUITES=coordinator mise run e2e-kind` |
| M4 | client jest | `mise run client-e2e-stack` |
| M5 | client jest, axe, pseudo, RTL, screenshot specs | `mise run client-e2e-stack` (journey and matrix) |

The whole-workspace test run and `mise run gate` are CI's; run a single targeted test locally.

## B. Visual pass (a person, real browser; before a milestone's review)

1. `scripts/local-stack.sh` (process mode), open the printed URL.
2. Sidebar shows "Coordinators" (empty state with "New coordinator"). Create `payments` with one
   project; reload; it is still there and reaches `running` without a daemon being named anywhere.
3. Chat: send a goal; the reply streams. Resize to phone width: chat, children, needs you are tabs.
4. Dark mode on and off: no hard-coloured element; focus rings visible; switch the language to
   Polish: no missing or key-shaped text; pseudo-locale pass.
5. As a viewer (second sign-in): every control that changes a coordinator is absent or disabled.
6. From M4: ask the coordinator (fake CLI: `@tool create_worktree {...}` as the prompt) to create a
   child, see its row and state; from a child session `@tool ask_coordinator {...}`; escalate from
   the coordinator; answer in "Needs you"; the child's transcript shows the answer.
7. Search the visible page text for `daemon`, `pod`, `node`, a daemon's name: none.

## C. Docs

`docs/user-guide/coordinators.md` (web client section), `web-client.md`, `agent-tools.md` updated in
the same PR as each milestone; the docs build and link check run in CI (Principle VII).
