# Quickstart

```sh
cd apps/client && npx jest tests/features/platform/shell
mise run client-e2e   # or: npm run e2e -- contextbar topbar desk-bottom
```

1. Mock export, 1920x1000, running coordinator: first message starts within 80 px of the top (SC-001).
2. 600, 800, 1440, 1920 px, English and Polish, on the desk, a session, All sessions: one bar line, no overlap (SC-002).
3. Details and the bar's menu reach every former header action and figure in one opening press (SC-003).
4. Eight daemons on one plan: status is one line; opened, one entry "8 daemons" (SC-004).
5. No Go to anywhere; Ctrl+K does nothing in the app (SC-005).
