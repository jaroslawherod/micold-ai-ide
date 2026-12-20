# Plan drift, M4 (#2460)

Where the M4 code differs from plan.md (*Design* 8) and tasks.md, and why each is accepted.

- **A pending slot is per sender and coordinator, written oldest slot first.** The plan keys the
  slots by coordinator alone. Then a frame from an old or hand-started daemon would replace the
  current daemon's pending frame, which the writer would then drop with it, losing that backup until
  the area's next commit. With the sender in the key only the current daemon's frames can be stored,
  and a coordinator's frames from it are still stored in arrival order, never an older over a newer
  (`area_backups.rs`, test `a_newer_frame_replaces_the_pending_one_and_is_never_overwritten_by_it`).
- **The current-instance check is in the SQL statement** (`INSERT ... SELECT ... WHERE EXISTS` on
  `coordinator_runtime`), not a read before the write: a removal marks the coordinator `removing`
  first, so no bundle is stored between that mark and the final delete of the backup.
- **A removing or removed coordinator keeps no new backup**, even from the daemon its row still
  names (FR-023 says "current dedicated instance"; a removal releases it).
- **Only `get_coordinator_runtime` reads the backup.** The other answers that carry a runtime view
  (start, restart, remove) leave `backup` absent, as the contract only names
  `get_coordinator_runtime`.
- **An over-cap notice does not replace a `restore_failed` cause** (M5 sets it; only a later
  successful restore clears it, FR-023). Until M5 nothing sets that cause.
- **Another tenant's daemon is not backed up.** The store keeps the default tenant's coordinators,
  so the link hands on frames only from a daemon whose announced tenant is none or the default.
- **`StateArea::bundle` takes the commit lock**, not a lock of its own: one bundle or commit at a time
  on the daemon, and the head it names is the one its bytes hold.
- **Creation and ledger writes are marked by `DaemonState`**, the watcher's commits by its thread:
  `StateArea` holds no reference to the daemon state.
- **`steady_peer` takes `dial::Pushes {facts, backup}`** instead of a second timing argument
  (clippy `too_many_arguments`).
- **The removal deletes the backup in its final step only**, as the area rows: a removal left
  `removing` (its pod not released) keeps it until a later removal or boot finishes.
- **A bundle goes in parts of 256 KiB, behind every other frame** (review A F1). The plan sends a
  bundle as one frame; at 4 MiB (about 5.4 MiB as base64) that frame could not be written within
  the link's 9 s deadline on an uplink under about 5 Mbit/s, and the orchestrator, which counts a
  frame only once it is whole, would read the link as silent. The frame gained `offset` (default 0,
  still version 119: the frame is unreleased); the daemon sends a bundle's parts back to back on the
  link's backup queue (one place), which the link's writer serves only when no other frame waits.
  The relink still sends every area, now paced by that queue (the accepted send-all cost).
- **The orchestrator joins a link's parts, one bundle at a time** (`area_backups::Joining`, review
  A F1, F3): a size over the cap, an out-of-place part, bytes past the size, or a notice of a size
  within the cap drop the frame, and the stored size is the bytes' length, not the daemon's claim.
- **The pending slots hold at most 64 MiB of bundles** (`PENDING_BUDGET`, review A F2): a frame that
  would pass it is dropped with a warning, and that area goes again with its next commit or relink.
  The current-instance check stays in the SQL statement; with the budget and one joining bundle per
  link, memory no longer grows with daemons x areas.
- **Files no task names** (review B F2): `crates/micold-core/tests/protocol_roundtrip.rs` (the
  version pin 118 to 119), `crates/micold-daemon/src/orchestrator/mod.rs` (`pub mod area_backups`
  and the `Shared` field holding them), `crates/micold-daemon/tests/one_session_per_worktree.rs`
  (the refusal of a bundle sent to a daemon, `server.rs`'s new arm).
- **No `ws.rs` change** (review B F3): T038 names it, but `get_coordinator_runtime` is answered by
  `coordinator_runtime::get`, which builds the view with `backup` in `coordinator_runtime.rs`;
  `ws.rs` calls it unchanged.
- **The other plan-drift lines are the script, not drift** (review B F4): the tasks name
  `migrations/{sqlite,postgres}/0020*`, `fixtures/orchestrator/{sqlite,postgres}/v0020.sql`,
  `packages/protocol/{schema/..,src/generated/client-api.ts}` and `tests/orchestrator/main.rs` in
  brace or short form, and `contracts/link-protocol.md`, `facts.rs` and `notes/old.md` are named as
  references, not as files M4 changes.
  Spelled out for the script (close unit): `crates/micold-daemon/migrations/postgres/0020_coordinator_area_backups.sql`,
  `crates/micold-daemon/migrations/sqlite/0020_coordinator_area_backups.sql`,
  `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0020.sql`,
  `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0020.sql`,
  `crates/micold-daemon/tests/orchestrator/main.rs` (the `mod coordinator_area_backup;` line) and
  `packages/protocol/src/generated/client-api.ts` (generated from the schema T033 changes).
- **TDD red evidence** (review B F1): cycle 17 wrote each layer's tests before its code, but took no
  separate red run. Red was re-taken afterwards against stubs for the daemon's timing, capability and
  link-guard behaviours (cycle 18); the core serde, `StateArea::bundle`, dirty marks and SQL store
  behaviours keep none. Accepted: their tests failed to compile before the code, and re-stubbing the
  store and git paths costs more than it shows. Every review fix after it has a recorded red run.
