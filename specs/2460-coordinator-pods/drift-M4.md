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
