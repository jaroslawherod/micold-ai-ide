# Quickstart: verify the coordinator in the web client

## A. Automated, per milestone

Use `mise run` tasks; do not call `cargo` directly (`mise tasks` lists them).

| Milestone | Fast loop | Gate |
|---|---|---|
| M1 | `mise run check`; `mise run test-core`; `pnpm --filter @micold/client test` | `mise run client-e2e-stack` (picks `coordinators.spec.ts`; all three engines in CI) |
| M2 | `mise run test-core` | `MICOLD_E2E_SUITES=coordinator mise run e2e-kind`; `mise run client-e2e-stack` |
| M3 | `mise run test-core`; targeted `scripts/build-lock.sh cargo test -p micold-daemon <name>` for the store | `MICOLD_E2E_SUITES=coordinator mise run e2e-kind` |
| M4 | client jest | `mise run client-e2e-stack` (`coordinator-children.spec.ts`, two windows) |
| M5 | `mise run test-core` (`queue.rs` tables); client jest | `MICOLD_E2E_SUITES=coordinator mise run e2e-kind` (mod `queue`); `mise run client-e2e-stack` (`coordinator-queue.spec.ts`) |
| M6 | `mise run test-core` (`pr_monitor.rs` tables); client jest, axe, pseudo, RTL, screenshot specs | `MICOLD_E2E_SUITES=coordinator mise run e2e-kind` (mod `prs`, the fake GitHub counts reads); `mise run client-e2e-stack` (journey and matrix) |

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
7. From M5: ask the coordinator (`@tool enqueue_task {...}` three times, with a gate of 1 or 2 free slots)
   and watch the Queue tab: running and queued rows, `after` shown as "waiting for ...", drag or
   move a queued row, cancel one, fail a worker so its dependent shows blocked; a second window shows
   the same order.
8. From M6, process mode (no GitHub): from a child `@tool report_pr {"number": 12}`; the row shows the
   chip with the number and `unknown`, and the PR view has no control that changes it. Then, on
   `scripts/local-stack-kind.sh` (the only stack with the fake GitHub): script the PR (`POST /__pr` on
   the fake, state `failing`), see one message in the child's inbox; set it `merged` and see "ready to
   close" on the row within 30 s.
9. Search the visible page text for `daemon`, `pod`, `node`, a daemon's name: none.

## C. Docs

`docs/user-guide/coordinators.md` (web client section), `web-client.md`, `agent-tools.md` updated in
the same PR as each milestone; the docs build and link check run in CI (Principle VII).
