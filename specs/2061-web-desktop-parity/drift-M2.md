# Plan drift — M2 (T031–T042b)

Files the M2 diff (d375596..HEAD) touched that plan.md / tasks.md did not name, and why.

| Path | Reason |
|---|---|
| `crates/micold-daemon/src/orchestrator/terminal.rs` | T042b: the relay's input serial became a shared `InputSerial` (`Arc<Mutex<u64>>`), taken and sent under one lock, so two sockets on one session never send the same serial. T042b names the behaviour, not the file. |
| `crates/micold-daemon/tests/orchestrator/ws_terminal.rs` | T042b red/green test: two sockets typing into one session both reach it. |
| `packages/protocol/src/api.ts`, `types.ts`, `wire.ts` | T032 plumbing: the `rename_session` request (`renameSession(daemon, session, name)`) on the client API and its wire shape, per contracts; T032 names only the daemon side. |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | Sends `rename_session` over the socket and maps its answer. |
| `packages/protocol/src/mock/index.ts` | The mock API implements `renameSession`, so component tests and the pseudo e2e run without a daemon. |
| `packages/protocol/tests/api.test.ts` | The API surface test lists the new method. |
| `apps/client/src/features/session/label.ts` | T033/T034: the label precedence (display name, label, translated "Untitled session") lives in one function shared by the sidebar and the overview. |
| `apps/client/src/components/LocationRow.tsx`, `OverviewCard.tsx` | Show sessions through `label.ts` and offer Rename (T034's "sidebar label"). |
| `apps/client/src/features/session/errors.ts` | Maps the new `not_renamable` refusal to its message. |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | Covers `not_renamable` in en and pl. |
| `apps/client/src/i18n/en.json`, `pl.json` | Strings for rename, paste, paste refusal, input refused while disconnected (T034, T036, T040 "en+pl"). |
| `apps/client/src/features/terminal/TerminalView.tsx` | The shared props type gains `active` (T038 switching). |
| `apps/client/tests/session/Switching.test.tsx` | T037 names the directory `apps/client/tests/session/`, not the file. |
| `docs/user-guide/web-client.md` | T042's guide part: paste, switching, rename, lost connection. |
| `specs/2061-web-desktop-parity/autopilot.md`, `tasks.md`, `tdd/cycle-log.md`, this file | Run bookkeeping. |
