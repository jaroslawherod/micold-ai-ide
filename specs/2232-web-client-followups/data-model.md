# Data model (#2232)

| Entity | Change |
|---|---|
| `ContentEntry` (Rust `micold-core` `client_api/messages.rs`, TS generated) | new `is_error: bool`, default false, omitted from the wire when false (as `cli_exited`). Set only on tool-result entries from the CLI's `is_error`. |
| Idle CLI exit | no new entity: the existing `Status` entry with `turn_end` and `cli_exited`, now also appended when the CLI exits with no turn in progress. |
| `SpawnRun` (`spawnTree.ts`) | `running: boolean` stays; new `end: "running" \| "done" \| "error" \| "exited"`. `exited`: `cli_exited` after the call; `error`: a result with `is_error` names the call; `done`: any other end (result, turn end, transcript closed). Invariant: `running === (end === "running")`. |
| Terminal input state (`TerminalView.web.tsx`) | `pending: Uint8Array[]` ref, bytes typed while `connection === "opening"`, capped at 64 KiB; flushed in order on live; cleared with `inputUnsent` set when the stream ends `disconnected`/`ended` or the cap is hit. Per mounted terminal, so per session. |
| `usePickedWorktree` (`sidebarState.ts`) | unchanged shape (`location: LocationId \| undefined`); cleared only by `openSession`, the wide-to-hidden effect and sign-out. |
| `ShellDrawer` (`AppShell.tsx`) | unchanged shape; built by `useShellDrawer` for home and Settings. |
