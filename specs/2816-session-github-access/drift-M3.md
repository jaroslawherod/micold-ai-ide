# Plan drift, M3

- `apps/client/app/(app)/_layout.tsx`, `apps/client/e2e/issue-confirmation.spec.ts`, `apps/client/src/features/shell/AppShell.tsx`: named by T061 and T062; the drift script does not read ts/tsx paths.
- `specs/2816-session-github-access/tdd/verification.md`: changed under `specs/`, which the script does not compare.
