# Research: 3074

## R1. One loop with a pure step

- **Decision**: one loop in the orchestrator that looks every 5 s; the decision is a pure function in `micold-core`.
- **Rationale**: every rule compares states over time (30 days, one hour, five minutes, pauses), so a level-triggered
  look also covers what an event would miss: a restart, a removed row, a replaced volume. Constitution IX rule 3
  asks for it. `coordination::messages::watch_worker_exits` and `Supervisor::restore` work the same way.
- **Rejected**: hooks at each event (link, stop, remove, start-up): the time rules need a timer anyway, and each
  hook would be one more place that decides. Two loops (making, forgetting): both need the same observation.

## R2. One creator, no lock of its own

- **Decision**: rely on `platform/state_lock.rs`: the data lock and, on PostgreSQL, an advisory lock let one
  orchestrator run on a database. The loop is one task, so what it made is in its next look.
- **Rejected**: a partial unique index or a fixed name for the daemon: a second guard for what cannot happen, and a
  fixed name could refuse a person's add (Edge Cases). `StoreHandle::begin_write` does not serialise writers on
  PostgreSQL, so a check in a transaction would not have been one.

## R3. The volume of a daemon that enrolled

- **Finding**: `listener_api.rs` answers `already_enrolled` for a daemon that holds a certificate, linked or not, and a
  daemon enrolls before its first link. A first start that enrolls and then fails, and loses its volume, can never
  succeed again.
- **Decision**: keep the volume when the daemon enrolled; ask after the unused token is revoked.
- **Rejected**: keeping every volume: a claim keeps the storage class and size it was made with, so after a wrong class
  is corrected the next try would wait on the old claim for ever. Asking whether it ever linked: the case above.
  Doing the same for a person's start: out of scope in the spec.

## R4. How a stop by a person is remembered

- **Decision**: one column `held_until` on `provisioned_daemons`, written only by a person's add, edit, stop and start.
- **Rejected**: `updated_at` of a stopped row: `Supervisor::restore` and a resumed stop write it too, a stop that cancels
  a start ends in `failed`, not `stopped`, and a stop that failed would look like a failed start.

## R5. Seen, without a column

- **Decision**: a version refusal sets `last_seen`; a record that has none gets the time of the first start after the
  upgrade.
- **Rationale**: a record is made only by a link (`Registry::confirm`) or a version refusal
  (`Registry::record_needs_update`), so from then on none lacks a time.
- **Rejected**: a "first listed" column in `daemons`, the snapshot type and the file store for records that only an
  upgrade can have. Cost of the choice: the API shows the upgrade's time as last seen for them.

## R6. Barred, without a column

- **Decision**: derived at each look: the certificate is revoked; the record's kind is a removed runtime
  (`RecordKind::Unsupported`); an id with the prefix `prov-` has no row; the last start failed with
  `identity_missing` or `volume_replaced` (`listener_api.rs` writes it); or `Supervisor::target` answers `Emptied`.
- **Rejected**: a stored flag: it would have to be cleared again when an administrator puts the volume back.

## R7. When a daemon that ran is no longer online

- **Decision**: 5 minutes after it was last seen, or after the orchestrator started (D12).
- **Rationale**: `Registry::restore` lists everything offline at a start, and a rollout takes a pod away for a minute or
  two. Without the pause each restart of the orchestrator would start a second, stopped daemon.
- **Rejected**: 180 s, the coordinators' relink bound: a slow image pull is longer, and nobody waits for this one.

## R8. A rebuild is a start

- **Decision**: a version mismatch becomes a failed start with that cause and is started again; no separate stop.
- **Rationale**: `crd`: the listener replaces the pod when the template's image changes, so the start only has to wait
  for the link. Pod backend: the start deletes the old pod and makes one with the new image. A stop in between
  would leave a `stopped` row when a restart cuts it off, which is not started while another daemon is online.
- **Rejected**: `Supervisor::replace` as it is, for that reason. It stays for the API's request.

## R9. How the client learns the state

- **Decision**: derive it from the snapshot's `provisioned` rows and `list_provisioners`.
- **Rejected**: a new snapshot field: a wire change and generated types for what the client can read already.

## R10. The daemon's settings

- **Decision**: `crd`: the template decides, the row's settings are a placeholder. Pod backend: the install's image and
  10 GiB, 2 CPU, 4 GiB, the values of the guide's example; the storage class is the cluster's default.
- **Rejected**: new settings for size: the spec leaves settings out, and `crd`, the default backend, has them in
  the template.

## R11. Edges

- **Decision**: a record that announces `edge-mcp` is neither a user's daemon nor forgotten.
- **Rationale**: edges share the registry (`link.rs`), but their life is the `Edge` resource's.
