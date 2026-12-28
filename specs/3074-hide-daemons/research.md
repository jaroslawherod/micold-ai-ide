# Research: 3074

## R1. One loop with a pure step

- **Decision**: one loop in the orchestrator that looks every 5 s; the decision is a pure function in `micold-core`.
- **Rationale**: the rules compare states over time (30 days, pauses), so a level-triggered look also covers what an
  event would miss: a restart, a removed row, a replaced volume. Constitution IX rule 3 asks for it.
  `coordination::messages::watch_worker_exits` works the same way.
- **Rejected**: hooks at each event: the time rules need a timer anyway, and each hook would be one more place that
  decides. Two loops (making, forgetting): both need the same observation.

## R2. One creator, no lock of its own

- **Decision**: rely on `platform/state_lock.rs`: the data lock and, on PostgreSQL, an advisory lock let one
  orchestrator run on a database. The loop is one task, so what it made is in its next look.
- **Rejected**: a partial unique index or a fixed name: a second guard for what cannot happen, and a fixed name could
  refuse a person's add (Edge Cases).

## R3. A start by the orchestrator keeps what it made, and cleans up only what never enrolled

- **Finding**: `listener_api.rs` answers `already_enrolled` for a daemon that holds a certificate, linked or not, and a
  daemon enrolls before its first link. A first start that enrolls, fails and loses its volume can never succeed.
- **Decision**: the backends undo nothing in such a start. After it failed the `Supervisor` writes the row (no longer
  `starting`, so the listener gets no new token), revokes the unused token, asks whether the daemon enrolled, and
  removes it from its target only when it did not. In that order the answer is final: what could still enroll is a
  token request answered in the same instant, whose pod would have to start before the next call.
- **Rejected**: keeping every volume: a claim keeps the storage class and size it was made with, so after a wrong
  class is corrected the next try would wait on the old claim for ever. Asking in each backend at each end of a
  start: the row is still `starting` there, so the listener can mint again (plan review F5). Doing the same for a
  person's start: out of scope in the spec.

## R4. Kubernetes and the listener heal what ran; the orchestrator does not

- **Finding** (`crd`, the default): the daemon is a Deployment, whose pod Kubernetes makes again; the listener rolls a
  changed image out (`reconcile.rs::roll_out`) and makes a missing workload again; an instance that is gone is made again
  at the orchestrator's start (`Supervisor::reinstate`).
- **Decision**: a daemon that ran is waited for. The one thing missing is that a daemon that links after its start failed
  stays `failed`: `Supervisor::linked` moves it to `running` (FR-013).
- **Rejected**: rebuilding on a version mismatch, starting a daemon that is away again: both act on a daemon that the
  listener may be bringing back at that moment, and a second start suspends or deletes it (plan review F1, F3, F4).
  The pod backend, which has no listener, keeps `replace_provisioned_daemon`, stop and start for its operator.

## R5. A person's stop holds

- **Decision**: a daemon that a person stopped stays stopped and counts as existing; `failed` with the cause `cancelled`
  is the same thing (a stop during a start), and so is `stop_failed` (a stop that failed; plan review r2 F2).
- **Rejected**: starting it again after an hour: a column, a migration, a new state arrow and a rule for what an
  operator with API access asked for. An upgraded install whose only daemon was stopped needs one API request.

## R6. Seen, without a column

- **Decision**: a version refusal sets `last_seen`; a record that has none gets the time of the first start after the
  upgrade.
- **Rationale**: a record is made only by a link (`Registry::confirm`) or a version refusal
  (`Registry::record_needs_update`), so from then on none lacks a time.
- **Rejected**: a "first listed" column in `daemons`, the snapshot type and the file store for records that only an
  upgrade can have. Cost of the choice: the API shows the upgrade's time as last seen for them.

## R7. A lost volume

- **Finding**: with `volumesPersist` off (the default) the listener asks for a token on a new volume, and
  `StoreLookup::volume_replaced` writes `failed{volume_replaced}` on the row. During a start the start's own writes replace
  that, so it would fail as `link_timeout` for ever (plan review F2). With `volumesPersist` on, the pod's identity check
  fails, which `Supervisor::target` reports as `Emptied`.
- **Decision**: a failed start of a user's daemon keeps a `volume_replaced` that the endpoint wrote while it ran; the listener
  asks again with every try to make the workload, so the record comes back when a step of the start wrote over it.
  The step reads both signs, and makes another daemon as soon as it sees one. The pod backend has no listener: a start of a
  daemon that enrolled ends with `volume_replaced` itself, when its claim is gone or the pod's identity check fails.
- **Rejected**: a stored flag: it would have to be cleared when an administrator puts the volume back. A new link outcome
  that ends the waiting start: it would also change how a coordinator's start ends.

## R8. Slow is not failed

- **Decision**: a start by the orchestrator waits 15 minutes for a daemon whose instance names no reason, and the
  existing 120 s for one that does.
- **Rationale**: the first pull of the daemon image can take longer than 120 s on a fresh install, and a try that is
  removed at 120 s starts it again. Nobody waits for the answer of this start.

## R9. How the client learns the state

- **Decision**: derive it from the snapshot's `provisioned` rows and `list_provisioners`, with one new optional field on a
  row, `lost`.
- **Rationale**: a lost row is never deleted, and a revoked or emptied one stays `running`, so without the field the client
  would wait for it while its replacement fails (plan review r2 F1). The loop computes the term anyway.
- **Rejected**: a field with the whole state: the rest can be read already. The client goes by the newest row: rows carry no
  time, so it is a field too, and a person's older daemon may be the one that is tried. Writing `failed` on a lost row: an
  operator could no longer stop it. A time rule for a daemon that ran
  and is away: one text that is true for both ("Waiting for Micold's workspace") needs none (plan review F4).

## R10. The daemon's settings

- **Decision**: `crd`: the template decides, the row's settings are a placeholder. Pod backend: the install's image and
  10 GiB, 2 CPU, 4 GiB, the values of the guide's example; the storage class is the cluster's default.
- **Rejected**: new settings for size: the spec leaves settings out, and `crd`, the default, has them in the template.

## R11. Which daemons are not forgotten

- **Decision**: those of a coordinator in `coordinator_runtime.live()` and of its workers (the row's `made_for`), and edges (records that announce `edge-mcp`), whose life is the `Edge` resource's.
- **Rejected**: the `coordinator` of `ProvisioningService::rows`: a store that does not answer reads as none there. Also a
  user's daemon that a coordinator's session or a unit runs on: a new query over three tables for
  work on a machine that nobody saw for 30 days. It counts as lost, as with the Forget action.
