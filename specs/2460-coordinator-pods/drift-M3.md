# Plan drift, M3 (#2460)

Where the M3 code differs from plan.md and tasks.md, and why each is accepted.

- **No wake on `linked` in `link.rs`.** The coordinator's task already looks every 2 s
  (`coordinator_hooks::POLL`) while it starts, recovers or runs, so a relink is seen within one poll; a
  wake would only save up to 2 s against a 180 s bound and adds a second path into the task.
- **The session probe now lists a coordinator's own session.** `list::ask(Sessions)` leaves out
  state-area projects (FR-018, so the user never lists them), so a running coordinator's session was
  never listed and the task restarted it every poll. `SessionProbe` asks `list::session_ids`, which
  counts every session the daemon runs, area sessions too. The same probe answers a provisioned
  daemon's replace and stop (`HasSessions`): a daemon running a coordinator's session now counts as
  running one, which is right; a coordinator's daemon is refused to the owner anyway (FR-015).
- **A briefing names a unit of a repository with no remote by its path alone** (`local:<path>`, not
  `local:<daemon>:<path>`): the project identity of such a repository holds the daemon id, and FR-011
  says a briefing names no daemon.
- **A refused session restart of a running coordinator is asked again on the next look, uncounted**
  (part 1). A probe that sees the daemon offline a moment before the link drops reads as "no session":
  the restart it asks is refused (offline) and costs nothing. A restart rides the directory's own
  deadlines (adding the projects by URL can take the clone deadline), so a stalled daemon slows that
  coordinator's task but does not stop it.
- **The briefing after a loss is stored in the runtime row's `last_briefing` when the instance is
  retired** (part 1), not built again when the session starts: an orchestrator restarted mid-recovery
  sends the same text (FR-014), and the old daemon's units are read only once, before they are stopped.
- **Removal writes `removing` with a state-only update** (`mark_removing`), so an instance the start
  task recorded a moment before is never written over and is released. The release asks
  `Supervisor::cancel`, waits for the slot, then `Supervisor::remove`, and asks again (up to 20 times,
  100 ms apart) while a start the task is taking under it still holds the row. All of a dedicated
  coordinator's area rows are deleted with it: its areas were only ever on its own instances, which are
  removed or revoked. A second removal while one runs repeats the steps on what is left; only the one
  that writes `removed` audits it, and a removal after that is refused `removed`.
- **Boot finishes a `removing` coordinator** (actor `orchestrator`) besides driving the watched ones.
- **The revocation of a lost daemon is a port of its own, `PodPorts::revoke`** (review B M3 F2), called
  by the task after `retire` removed the row. The task's unit test
  `an_area_missing_answer_to_a_restart_retires_the_instance` and
  `a_retire_that_cannot_remove_the_row_records_no_loss` assert that a retired instance's daemon is
  revoked, and only once its row is gone. The in-process harness has no CA, so no enrollment service,
  and `Ports::revoke_daemon` does nothing without one: the call to `revoke_daemon` itself is not run by
  a test of this milestone; kind C7 checks the old instance is gone.
- **T027's mid-removal restart writes `removing` into the store with the orchestrator stopped**, as a
  crash right after that write leaves it, and checks the next orchestrator finishes it; an in-process
  stop mid-removal cannot be timed.
- **No `scripts/e2e-inventory.txt` rows for C7 to C9**: that registry holds the `kube-prod-e2e`
  matrix's shards (prod, local, upgrade), and its test refuses a shard outside the matrix; the
  `coordinator` shard runs from `scripts/e2e-kind.sh` (`MICOLD_E2E_COORDINATOR=1`), as C4 to C6 do (M2).
- **The relink bound is `provisioner.crd.relinkSeconds`** (env `MICOLD_COORDINATOR_RELINK_SECS`,
  default 180), carried on `CoordinatorTemplate::relink_secs` into the task's `Bounds`; CI's
  `ci/coordinator.yaml` sets 150.

## Files, against the task lines (review B M3 F1, `plan-drift.sh M3`)

- **No change in `provisioning/crd.rs` (T028).** The take-over of an interrupted row needed none: a
  `Failed {interrupted}` (or `listener_not_running`) row is started again by `Effect::ResumeInstance`
  through `Supervisor::start`, whose `begin_start` takes the existing row and whose crd `ensure`
  already resumes an instance that exists (M2). Proven by
  `a_restarted_orchestrator_takes_over_starts_and_recoveries_without_a_second_instance` (never two
  instances, attempts unchanged).
- **No change in `ws.rs` (T030).** `remove_coordinator` already called `coordinator_runtime::remove`
  (M1); the removal path is in `coordinator_runtime::remove` (`mark_removing`, area rows, units
  stopped, release) and `CoordinatorHooks::release` in `coordinator_hooks.rs`.
- **`coordinator_hooks.rs`**: the adapter of M2 holds the ports the recovery needs (`retire`,
  `revoke`, `linked`, `session_listed`), the release of a removed coordinator's pod, the boot's
  finishing of a `removing` row, and one task per coordinator (`Driven`).
- **`list.rs`**: the session probe (`session_ids`), counting area sessions; `Probed::Live` keeps only
  those that run for the watch of FR-009 (`hosts`: an exited, failed or interrupted session is one
  that ended), `Probed::Every` keeps every one for a replace or a stop (review A2 M3 F1).
- **`directory.rs`**: the `SessionProbe` over `list::session_ids`.
- **`provisioning/service.rs`, `provisioning/mod.rs`**: `sessions_probed`, the probe the task asks
  through the service, over `DaemonProbe::live_sessions` (review A2 M3 F1).
- **`catalog.rs`, `state.rs`** (review A M3 F6): a restart that requires the area archives a session
  that no longer runs there, so the new session takes the area; a running one still holds it.
- **`tests/orchestrator/ws_coordinator_runtime.rs`** (review A M3 F6, review B2 M3 F1): the test of
  that archive (`a_restart_in_the_area_replaces_a_session_that_no_longer_runs`), beside the area
  start tests of M1, not in T029/T030's `coordinator_pods.rs`.
- **`deploy/helm/micold/{ci/coordinator.yaml, templates/deployment.yaml, values.schema.json,
  values.yaml}`, `docs/user-guide/daemon-templates.md`**: the relink bound's knob
  (`provisioner.crd.relinkSeconds`, env `MICOLD_COORDINATOR_RELINK_SECS`), documented, and set to 150 s
  in CI's coordinator shard.

## Review A M3 round 1 fixes

- **One task per coordinator** (F2): `DedicatedPods::drive` claims the coordinator in a set; the
  boot's reconcile, a create and a restart in the same moment make one task. A task that ends while it
  is asked for again goes on.
- **A lost row that cannot be removed records no loss** (F3): `retire` cancels a start in flight and
  removes the row first (as the removal's release does); refused 20 times, the tick stores nothing and
  the next look tries again. Units are stopped only once the row is gone.
- **A removal whose pod is not released stays `removing`** (F4), warned; the next removal or boot
  finishes it.
- **A row or link that cannot be read decides nothing** (F5): `Observation::linked` is `Option<bool>`.
- **A third session end retires the instance like a loss** (F7, `Effect::Retire`), and a removal stops
  the coordinator's running units on its pod.
- **A loss clears `last_briefing`** (F8); `retire` stores the briefing after the loss, and a recovery
  without one builds it from the records at start.

## Review A M3 round 2 fixes

- **A replace or a stop sees every session again** (F1): `DaemonProbe::sessions` lists every session,
  ended ones too (#1957, FR-007a); only the coordinator watch asks `live_sessions`.
- **A retire that fails after a session start's answer is tried again before the record is stored**
  (F2, `Ticked::Retiring`): the session started and the attempt counted are kept; with no answer
  the tick still stores nothing.
- **A runtime row that cannot be read ends nothing** (F3): `PodPorts::load` answers `Err`, the tick
  `NotRead`, and the task looks again after `poll`.
- **Boot clears `unlinked_since`** of every watched row (F4): the relink bound counts only time this
  orchestrator watched.
- **The briefing after a session end names the coordinator's running units on every daemon** (F5); the
  one after a loss names those on the lost pod, and a retire done again names the units the first one
  stopped there (F6).
