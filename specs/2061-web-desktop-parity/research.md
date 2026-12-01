# Research: Web client replaces the desktop app (#2061)

Each entry: Decision, Rationale, Alternatives rejected. Versions checked against npm on 2026-12-01.

## R1 — How terminal output reaches the browser: a raw byte log, not grid frames

**Decision**: The daemon keeps, per running PTY process, an in-memory **output log**: the raw bytes
the PTY produced, in a ring of at most `TERMINAL_LOG_BYTES` = 4 MiB, addressed by byte offset since
the process started. The reader thread in `crates/micold-daemon/src/supervisor.rs` (the
`parser.advance(..)` loop, about line 793) appends every chunk to the log before it feeds the VT
parser. The browser renders the bytes with xterm.js (R2).

**Rationale**: FR-012 defines positions as byte offsets and asks for exactly-once replay plus live
output; a byte log gives that directly (replay `[R, end)`, then live from `end`). The daemon's
existing stream is `GridFrame`s (`crates/micold-core/src/protocol/grid.rs`): lossy and convergent
by design (messages.rs header), with no byte position, so it cannot satisfy FR-005/FR-012 or SC-004.
Rendering grid frames in the browser would also mean writing a terminal renderer; xterm.js is a
maintained one with IME, selection, alternate screen and bracketed paste (FR-003, Edge *Browsers*).

**Alternatives rejected**: (a) a browser renderer for `GridFrame` — no byte positions, a renderer to
build and keep in step with alacritty's model; (b) re-emitting grid state as VT on attach — not the
bytes the session emitted, so "rendered as the session emitted them" (US1-2) is approximate.

**Consequences**: memory is bounded at 4 MiB per running process (stated in the user guide; the
Edge *Large output* cap). Bytes older than the ring are gone: a resume from there gets a gap marker
(FR-012). History restored after a daemon restart (`crate::history::seed`) is in the grid, not in
the log; the log of the new process starts at 0 with a new **stream epoch** (R4).

## R2 — Terminal renderer: xterm.js 6

**Decision**: `@xterm/xterm` 6.0.0 (npm `latest`), `@xterm/addon-fit` 0.11.0 (window resize →
cols/rows, US1-4), `@xterm/addon-unicode11` 0.9.0 (wide glyphs as the desktop's alacritty grid
showed them). `@xterm/addon-web-links` 0.12.0 is deferred to M4 (clickable links are an M4
inventory item). Scrollback in the browser: 10 000 lines.

**Rationale**: the de-facto browser terminal; ships its own types; DOM renderer works in Chromium,
Firefox and WebKit, which the stack e2e runs (Principle VI). MIT licensed.

**Alternatives rejected**: `xterm` (unscoped, deprecated name); the 6.1 beta line; hterm (no
maintained npm package with types).

**Integration**: react-native-web renders `View` as a `div`; a web-only component
(`TerminalView.web.tsx`) mounts xterm on that element through a ref. The non-web file is a
placeholder that says terminals are web-only (Out of Scope: native targets).

## R3 — "Terminal" kind: a session whose primary process is a login shell

**Decision**: "Terminal" in the new-session form starts a session with the daemon's regular-terminal
primary process (the "mode-selected primary shell" of `SessionProcess::Primary`, messages.rs:53).
T001 found no shell-primary create: `TerminalMode::Regular` (`crates/micold-core/src/session.rs`)
is set by no `ClientMsg` (no variant of `messages.rs` carries a `TerminalMode`; `state.rs` only reads
it). So the orchestrator sends `SessionCreate { kind: Terminal }` for the location (the reply rides on the start: `server.rs`
starts the provider's CLI as the primary at once, so M1b may `SessionStop` it), then `SessionOpenShell { session, instance }`, and the stream
addresses that process (`process: Shell(instance)`, R5). Both
paths keep the client contract (contracts/terminal-ws.md) unchanged: the client names a kind, the
orchestrator picks the daemon messages.

**Rationale**: the desktop's "Regular terminal" ran this way; Assumption 1 of the spec says M1 adds
no new daemon session behaviour.

## R4 — Stream epoch

**Decision**: every output chunk carries `(epoch, pos)`. `epoch` is a per-daemon-process counter
bumped whenever a session's PTY process (re)starts. A resume with another epoch than the current one
is served from the current log's oldest retained byte, preceded by `terminal_reset` so the client
clears xterm before writing. Position ranges never span two epochs.

**Rationale**: positions are "since start" (FR-012); a restart starts a new byte sequence, and a
client must not splice two sequences.

## R5 — Path from browser to PTY

**Decision**: browser → `/api/ws` (orchestrator) → the daemon's link, as one **virtual connection**
per browser socket (`crates/micold-daemon/src/orchestrator_link/virtual_conn.rs`, already used by
`read_session`). The orchestrator translates client-API requests to existing `ClientMsg`s
(`SessionCreate`, `SessionInput`, `SessionResize`, `SessionKill`, `SessionDelete`,
`WorktreeRename`) plus two new ones for the log: `TerminalLogOpen { session, process, epoch,
from }` / `TerminalLogClose { session }`, answered by new `DaemonMsg`s `TerminalLogBytes { session,
epoch, pos, bytes }`, `TerminalLogGap { session, epoch, from, to }`, `TerminalLogReset`.

**Rationale**: one implementation of every session command (virtual_conn.rs header); the schema
hash guard (`SCHEMA_HASH`) refuses a daemon from before this change, which already shows as
`needs_update` (DaemonStatus).

**Back-pressure**: per browser socket, per opened terminal, the orchestrator holds at most 1 MiB of
unsent output; past that it drops the queue and sends a gap (`terminal_gap`) from the last sent
position, so one fast session cannot stall another or the socket (Edge *Concurrency*: "output of a
session not shown does not slow the shown one"). The client closes the stream of a session it stops
showing.

## R6 — Encoding of bytes on `/api/ws`

**Decision**: text frames stay the only frame type (1732 FR-006 keeps binary refused); output and
input bytes are base64 in a `data` field. Input is a UTF-8 string from xterm's `onData` re-encoded to
bytes by the orchestrator; paste goes through the same path (xterm adds bracketed-paste markers when
the session enabled mode 2004, US1-5).

**Alternatives rejected**: binary frames — would amend the 1732 contract's binary refusal and its
malformed-frame counter for a ~33% size win the loopback SC-002 budget does not need.

## R7 — Rename (FR-013)

**Decision**: rename sets the location's display name with the existing `WorktreeRename`
(`display_name`), which is what the desktop's rename did (its catalog sync mirrored "display-name
overrides"). The session row shows the display name, else the session's `SessionLabel`, else the
translated "Untitled session" label. No new daemon persistence.

## R8 — Authorization (D1, isolated)

**Decision**: one function, `may_drive(identity, daemon) -> bool` in a new
`crates/micold-daemon/src/orchestrator/authz.rs`, called for every request `classify` marks
`Access::Write`. Today it returns whether the identity may see the daemon (D1: every signed-in user
who sees a daemon may drive it). A refusal is `error {code: "refused"}`. Revising D1 changes this one
function and its tests only.

## R9 — i18n

**Decision**: every new string goes in `apps/client/src/i18n/en.json` and `pl.json` through the
existing translator; the eslint `i18next/no-literal-string` rule and `tests/i18n/catalog.test.ts`
(missing keys) already enforce FR-010; the pseudo-locale e2e (`e2e/pseudo.spec.ts`) is extended to
walk the M1 screens (SC-005). Daemon refusal reasons arrive as an `ErrorCode` plus the daemon's
`ErrorKind`; the client maps the kind to a catalog message and shows the daemon's sentence only as
detail.
