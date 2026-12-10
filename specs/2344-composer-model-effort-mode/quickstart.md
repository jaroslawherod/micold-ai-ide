# Quickstart: validate composer model, effort and mode controls (#2344)

## A. Automated

| What | Command | Expect |
|---|---|---|
| Client API types, schema and vectors fresh | `mise run api-types -- --check` | exit 0 |
| Orchestrator forwards `set_model`, row carries `model` | `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator a_sessions_model` | pass |
| Core client API (request parse, classify, diff) | `mise run test-core` | pass |
| Client unit tests (chips, composer layout, menu) | `cd apps/client && npx jest tests/transcript` | pass |
| Mock-build e2e, 3 browsers | `cd apps/client && npx playwright test e2e/composer.spec.ts e2e/phone.spec.ts e2e/pseudo.spec.ts` | pass |
| Real stack e2e, 3 browsers | `cd apps/client && npx playwright test -c playwright.stack.config.ts e2e/stack/structured.spec.ts` | pass |
| Merge gate | `mise run gate` | pass |

Contracts: [client-api.md](contracts/client-api.md), [client-ui.md](contracts/client-ui.md).

## B. Manual pass (local stack)

Prerequisite: `mise run local-stack` (or `MICOLD_LOCAL_MODE=process`), sign in with
`mise run local-stack-link`, open a structured Claude Code session.

1. Under the pill bar, read "Model: Default", "Effort: ..." and "Mode: ..." with no menu open
   (US1-1, US2-1, SC-002).
2. Open the Model chip: Default, Sonnet, Opus, Haiku, the current one marked (US1-2). Pick Opus:
   the chip reads "Model: Opus" (US1-3); send a prompt; reload the page: still Opus (SC-003).
3. Open the "+" menu: Attach, Slash commands, Expand editor only (US2-3).
4. Pick Bypass in the Mode chip: the confirmation shows first (US2-2).
5. Open the same session in a second window; change the model in the first: the second shows it
   within 2 s (US3-1, SC-004).
6. Narrow the window to 360 px (or use a phone): the chips wrap, the input is not clipped; repeat in
   Firefox and Safari/WebKit (Principle VI).
7. Stop and restart the session: the model chip still shows Opus (FR-004).
