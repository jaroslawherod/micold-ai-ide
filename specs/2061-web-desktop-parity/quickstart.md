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

## D. Structured sessions (M3b)

```sh
mise run client-test               # transcript stream.ts, TranscriptView, Composer, New session
mise run client-e2e-stack          # e2e/stack/structured.spec.ts: a stand-in claude (e2e/stack/fake-cli)
pnpm --filter @micold/client e2e   # pseudo-locale walk of the transcript and composer
```

1. With `claude` on the daemon's `PATH`, choose **New session**, pick **claude_code**, tick
   **Structured transcript**, Start. The transcript opens with the prompt box.
2. Write a prompt, press Ctrl+Enter (Cmd+Enter on a Mac): the prompt and then the reply appear
   without a reload. Tool calls show collapsed; **Show details** opens one.
3. Stop the orchestrator: the box says prompts cannot be sent. Start it: the transcript returns.
4. Switch the locale to Polish: the transcript, composer and the Structured choice are Polish.
