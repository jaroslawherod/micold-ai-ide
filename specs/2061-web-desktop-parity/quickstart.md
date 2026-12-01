# Quickstart: #2061 M1

## A. Unit and integration

```sh
mise run test-core                 # TerminalLog, client_api messages, schema drift
scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_terminal
mise run client-test               # stream.ts, dialogs, i18n catalog
```

## B. In the browser against the real stack

```sh
scripts/local-stack.sh && mise run client-start   # local stack + web client
```

1. Sign in, choose **New session**, pick a location and **Terminal**, Start. The session opens.
2. Type `echo hello`, Enter: `hello` appears. Run `htop`, resize the window: it redraws.
3. Paste two lines: they arrive as one paste.
4. Reload the page: earlier output is shown, then live output continues.
5. Rename the session; the sidebar shows the new name. **End session** → Confirm: it leaves the list.
6. Switch the locale to Polish: every M1 label, confirmation and error is Polish.

## C. End to end (three browsers)

```sh
mise run client-e2e-stack          # e2e/stack/terminal.spec.ts: SC-001, SC-002, SC-003, SC-004
pnpm --filter @micold/client e2e   # pseudo-locale walk of M1 screens (SC-005)
```
