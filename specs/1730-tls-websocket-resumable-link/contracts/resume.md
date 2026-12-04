# Contract: resumable routed conns (#1730, both carriers)

Terms: a **conn** is one routed `ConnectionId` (#1726). Each direction of a conn is a stream with
a dense `RoutedHeader.seq` from 1, assigned by its sender.

## Steady state

- The sender keeps every frame in its `Backlog` until acked.
- The receiver delivers `seq == last + 1`, drops `seq <= last` silently, and acks
  (`LinkAck { conn, seq }`) at most every `ACK_INTERVAL` or `ACK_EVERY` frames.
- Backlog over `MAX_BACKLOG_FRAMES` or `MAX_BACKLOG_BYTES`: oldest frames evicted and counted.

## Link loss

- Both sides park the link's conns for `RESUME_WINDOW` (15 min). Sessions are not touched
  (FR-006). Client requests sent meanwhile are queued in the orchestrator's inbound backlog;
  subscribe and unsubscribe while parked apply on resume.
- The orchestrator does not send `OutcomeUnknown` / `StreamEnded` at loss any more; it does so at
  `RESUME_WINDOW` expiry, or when the daemon relinks without the conn.

## Relink

1. Daemon preamble `streams`: one `ConnPosition` per parked conn.
2. After `Welcome`, orchestrator sends `LinkResume { conns }`: `last_seq` per conn it still holds.
   Conns only the daemon holds are closed by the daemon; conns only the orchestrator holds end
   for their clients with `StreamEnded(DaemonOffline)` (daemon restarted).
3. Per conn, daemon: if `oldest_seq > last_seq + 1`, first sends routed `StreamGap { frames,
   bytes }` (counts of evicted frames after `last_seq`); then frames `> last_seq` in order; then
   live frames. An `ended` conn sends its remaining frames, then its end, once.
4. Orchestrator resends inbound frames `> inbound_last` per conn.
5. The orchestrator forwards `StreamGap` to every client of the conn as a client-visible gap
   notice (the client API maps it to its own gap message: `/api/ws` `terminal_gap`-like
   `stream_gap { stream, frames, bytes }`), then the frames.

## Orchestrator restart

No parked state; the relinking daemon's conns are all closed by step 2. Clients reconnect and
resubscribe; a terminal reader with a `TerminalLogCursor` gets a replay or `TerminalLogReset`
(#2061, unchanged); a subscription without a position gets `StreamGap { frames: None, bytes: None }`
("unknown", FR-008).

## Several clients, one stream

A socket client is its own conn (#1726 routes one client key to one conn), so its position is its
own. An `/api/ws` client's terminal or feed is relayed from a conversation of the orchestrator's
own (`orchestrator/terminal.rs`, `list::Conversation`), itself one conn: that conn resumes from
the orchestrator's last received seq and each socket's `Outbox` keeps that socket's own position,
so neither client sees a duplicate (Edge Cases). One conn's resume or gap never affects another.
