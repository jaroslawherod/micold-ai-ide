# Quickstart: validate attach any file (#2371)

## A. Automated

1. `mise run test-core` (limits, names, store, line encoding, saved queue, wire).
2. `scripts/build-lock.sh cargo test -p micold-daemon --test structured_input --test structured_input_saved` (delivery, refusal, restart, delete).
3. `mise run api-types -- --check` (generated schema and types current).
4. Client: `pnpm --filter @micold/client test -- transcript/attachments` (picture tests unedited).
5. `mise run test-sandbox` (file readable in the container).
6. `mise run gate` before pushing.

## B. Visual pass (Chromium, Firefox, Safari)

1. Open a structured session in the web client. Attach a `Trace-x.json.gz`, a `.log` and a `.pdf` with the paperclip, then drop a `.csv`: four chips, no refusal.
2. Send "report the size of each attached file". The agent names all four with correct sizes; `sha256sum` of each path matches the originals.
3. Attach a file of 9 MiB plus one byte: refused with a sentence naming it and "9 MiB". Attach 11 small files: the 11th is refused naming "10 files".
4. Attach a PNG renamed `x.txt`: arrives as a picture. Attach a text file named `x.png`: arrives as a file.
5. Send two files named `a.log` in two messages: both readable, neither overwritten.
6. Queue a message with a file during a turn, restart the daemon: delivered once.
7. Delete the session: `<data_local_dir>/attachments/<session>` is gone.
8. Read `docs/user-guide/web-client.md`: limits stated as above.
