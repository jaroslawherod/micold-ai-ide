# Data model: #2061 M1

## Daemon (in memory, not persisted)

**TerminalLog** (one per running PTY process, `crates/micold-daemon/src/terminal_log.rs`)

| Field | Type | Rule |
|---|---|---|
| `epoch` | `u64` | from a per-daemon counter, bumped at each PTY process start (research R4) |
| `start` | `u64` | position of the oldest retained byte |
| `end` | `u64` | position after the newest byte; only grows |
| `ring` | bytes | `end - start <= TERMINAL_LOG_BYTES` (4 MiB) |
| `readers` | broadcast | live appends `(pos, bytes)` to open streams |

Operations: `append(bytes)`; `read_from(r) -> Replay { gap: Option<Range<u64>>, from, bytes }`
where `r < start` gives `gap = r..start`, `r > end` is clamped to `end` (a client ahead of the log
is reset: `terminal_reset`). Invariant: for any `r`, `replay(r)` then live appends cover
`[max(r,start), ∞)` with no byte twice (FR-005, FR-012).

## Orchestrator (per browser socket)

**OpenTerminal**: `{ daemon, session, epoch, sent_pos, queued_bytes }`. At most one per session per
socket. `queued_bytes > 1 MiB` → drop queue, emit `terminal_gap { from: sent_pos, to: live_pos }`.

## Client API (contracts/terminal-ws.md)

New request kinds: `create_session`, `list_providers`, `open_terminal`, `close_terminal`,
`terminal_input`, `terminal_resize`, `end_session`, `rename_session`. New server messages:
`session_created`, `providers`, `terminal_opened`, `terminal_output`, `terminal_gap`,
`terminal_reset`, `terminal_ended`, `ok`.

`Session` row (existing, `client_api::messages::Session`) gains `display_name: Option<String>` and
`exit_status: Option<i32>` (shown "ended" with status, FR-007).

## Web client (in memory)

**TerminalStreamState** (`apps/client/src/features/terminal/stream.ts`, pure TS)

| Field | Rule |
|---|---|
| `epoch`, `next` | next unseen position; a chunk with `pos < next` is trimmed to `[next, …)`, `pos > next` without a gap message is a protocol error (reopen) |
| `connection` | `live` / `disconnected` / `ended`; input accepted only when `live` (FR-007, FR-009) |
| `serial` | input serial, monotonic per session per socket |

State transitions: `opening → live` on `terminal_opened`; `live → disconnected` on socket loss;
`disconnected → opening` on reconnect with `from = next`; `* → ended` on `terminal_ended`;
`terminal_reset` clears the terminal and sets `next` to the new epoch's start.
