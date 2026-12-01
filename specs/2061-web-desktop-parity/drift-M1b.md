# Plan drift — M1b (T012–T016)

Files the M1b diff (f22161c..94fc07d) touched that plan.md / tasks.md did not name, and why.

| Path | Reason |
|---|---|
| `crates/micold-core/src/protocol/messages.rs` | New `DaemonMsg::TerminalLogEnded {session, epoch, pos, exit_status}`: the daemon sent no `SessionExited`, so the orchestrator had no event to relay as `terminal_ended` (FR-007). |
| `crates/micold-core/src/protocol/version.rs` | Protocol version 85 → 86 for the new message. |
| `crates/micold-core/tests/protocol_roundtrip.rs` | Round-trip case for `TerminalLogEnded`. |
| `crates/micold-core/tests/schema_hash.rs` | Schema hash pinned to the new protocol shape. |
| `crates/micold-daemon/Cargo.toml` | `base64` (workspace dep) for `terminal_output` payloads (FR-012). |
| `crates/micold-daemon/src/orchestrator/list.rs` | The daemon connection helper (`open`/`send`/`recv`/`welcome`) widened to `pub(crate)` and reused by `directory.rs`/`terminal.rs` for session control and the log stream, instead of a second client. |
| `crates/micold-daemon/src/orchestrator/mod.rs` | Declares the new `terminal` module (T015 names the file, not its registration). |
| `crates/micold-daemon/src/server.rs` | Sends `TerminalLogEnded` at PTY EOF; `reaped_exit_code` waits up to 2 s for the process to be reaped so the end carries an exit code. |
| `crates/micold-daemon/src/supervision.rs` | `ExitOutcome::code()` maps the reaped outcome to the exit code (0, `exit status N`, `None` for a signal), with a unit test. |
| `crates/micold-daemon/tests/orchestrator/main.rs` | Registers the two new test modules `ws_session_control` and `ws_terminal`. |

## Notes

- The conformance check's `MISSING contracts/terminal-ws.md` is spurious: T016 refers to it relative to
  the feature directory, and `specs/2061-web-desktop-parity/contracts/terminal-ws.md` exists.
- The >1 MiB per-socket backlog cap that turns into `terminal_gap` (T015) is covered by a unit test in
  `orchestrator/terminal.rs` only, not by the `ws_terminal.rs` integration test: producing over 1 MiB of
  unread PTY output against a real daemon is slow and timing-dependent. The integration test covers
  `terminal_gap` from an old `from` offset.
