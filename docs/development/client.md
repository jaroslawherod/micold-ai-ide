# The web client

A React Native app built with Expo and exported for the web, in a pnpm workspace beside the Rust one. Every
screen follows the [UI design rules](ui-design-rules.md).

## Layout

| Path | What it holds |
|---|---|
| `apps/client/app/` | expo-router routes |
| `apps/client/src/features/<domain>/` | screens and components of one domain; `platform` is the shell around them |
| `apps/client/src/ui/` | building blocks that more than one domain uses |
| `apps/client/src/platform/api/` | `select.ts`, the one place that picks the mock or the real client |
| `apps/client/src/i18n/`, `src/theme/` | catalogs and the theme |
| `apps/client/tests/`, `e2e/` | Jest and Playwright |
| `packages/protocol/` | `@micold/protocol`: API types, the real client and the mock (`/mock`) |

## Tasks

| Task | Does |
|---|---|
| `mise run web` | dev server against a real orchestrator (`EXPO_PUBLIC_ORCHESTRATOR_URL`) |
| `mise run client-web-mock` | dev server against the in-memory mock |
| `mise run client-test` | lint, typecheck, Jest |
| `mise run client-e2e` | Playwright against the mock in Chromium, Firefox and WebKit |
| `mise run client-e2e-real` | a few cases against a real orchestrator and daemon; on demand |
| `mise run client-visual` | pixel diff against baselines from the merge base |

On a fresh Linux machine, run `pnpm --filter @micold/client exec playwright install --with-deps` once.
CI fails a production export that contains the mock.

## Generated files

Never edit them by hand; a drift check in CI compares them.

- **API types** (`packages/protocol/schema/`, `src/generated/`): after changing a wire type in
  `micold-core/src/platform/client_api/messages.rs`, run `mise run api-types`.
- **Board behaviour:** `packages/protocol/tests/vectors/board-scenarios.json` keeps the orchestrator and the
  mock alike. Change the scenario first.
- **Theme tokens** (`src/theme/tokens.generated.ts`): change the Rust tokens, then run
  `scripts/dev/build-lock.sh cargo run -p micold-core --bin micold-tokens-ts -- apps/client/src/theme/tokens.generated.ts`.
