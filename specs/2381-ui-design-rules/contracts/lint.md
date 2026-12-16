# Contract: design-token lint (M4)

Files: `apps/client/eslint-rules/design-tokens.js` (rules), `apps/client/eslint.config.js` (wiring),
`apps/client/eslint-suppressions.json` (baseline), `apps/client/tests/lint/designTokens.test.ts`.

| Rule | Reports | Allowed |
|---|---|---|
| `design-tokens/no-raw-radius` | numeric literal for `borderRadius`, `border*Radius` not equal to a `shape` value | `shape.*`, `0`, `9999` pill via `shape.full` |
| `design-tokens/no-raw-spacing` | numeric literal for `padding*`, `margin*`, `gap`, `rowGap`, `columnGap`, `inset` shorthands not in `spacing` | `spacing.*`, `0`, `"auto"` |
| `design-tokens/no-raw-type` | `fontSize`, `lineHeight`, `letterSpacing`, `fontWeight`, `fontFamily` literals | `AppText` roles, `src/theme/**`, `src/platform/fonts.ts` |
| `no-restricted-imports` | Paper `Button`, `TextInput`, `Dialog`, `Text`, `Surface`, `Card` | `src/components/ui/**`, `src/theme/**` |
| `no-restricted-syntax` (existing) | raw colors | `src/theme/**` |

Scope: `src/**` and `app/**`; tests and `e2e/` excluded. The message names the file, line and the token to use and links the
rules doc section.

Baseline: `eslint . --suppress-all` once, at M4, after the rules are registered. CI runs `eslint .` as today (`pnpm lint`),
which fails on any violation beyond the suppression counts and on any now-unused suppression. M5 area PRs run
`eslint . --prune-suppressions` for their files; the Jest test fails if the suppression total exceeds the M4 total. M6 deletes
the file and the test then asserts it is absent.

Seeded checks (tests first): `borderRadius: 7` fails with file and line (US3 scenario 1); `borderRadius: shape.medium` passes;
a new violation in a file with suppressions fails; removing a violation without pruning fails with the unused-suppression
message; `import { Button } from "react-native-paper"` fails outside the kit.
