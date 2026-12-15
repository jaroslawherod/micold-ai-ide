# Contract: memory state on the wire

New daemon protocol items in `micold-core/src/protocol/messages.rs` (exact placement beside the
existing status messages is found by the first M3 task with `grep -n "Status" messages.rs`):

- `DaemonMsg::Memory { snapshot: Option<MemorySnapshot> }`: pushed when a sample differs in
  `percent_used`, `events` or availability from the last pushed one, and sent once on attach.
- `ClientMsg::MemoryRequest`: answered with the same message (the "health endpoint" of FR-012).

Client API (`client_api/messages.rs`): the orchestrator relays it as a `memory` field of the daemon's
status entry. `scripts/api-types.sh` regenerates `packages/protocol/**`; `--check` is part of the
gate. A protocol-version bump follows the existing handshake rule (`protocol/version.rs`).

Client: `percent_used > 85` shows a banner built from the shared notice primitive; `None` shows
nothing; `lost_to_oom` shows a marker on the session row with a dismiss action; `WaitingForMemory`
shows a "waiting for memory" badge.

Log (daemon, `tracing`, target `micold_daemon::memory`): one `info` line per sample with any
non-zero delta, `oom=<d> oom_kill=<d> max=<d>`; none when all zero. `None` logs one line per
process lifetime.
