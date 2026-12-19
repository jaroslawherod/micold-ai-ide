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
- **T026's "old id revoked" is not asserted in-process**: the test harness has no CA, so no enrollment
  service, and `Ports::revoke` does nothing without one. The call to `revoke_daemon` is not asserted
  by any test of this milestone; kind C7 checks the old instance is gone, not its revocation.
- **T027's mid-removal restart writes `removing` into the store with the orchestrator stopped**, as a
  crash right after that write leaves it, and checks the next orchestrator finishes it; an in-process
  stop mid-removal cannot be timed.
- **No `scripts/e2e-inventory.txt` rows for C7 to C9**: that registry holds the `kube-prod-e2e`
  matrix's shards (prod, local, upgrade), and its test refuses a shard outside the matrix; the
  `coordinator` shard runs from `scripts/e2e-kind.sh` (`MICOLD_E2E_COORDINATOR=1`), as C4 to C6 do (M2).
- **The relink bound is `provisioner.crd.relinkSeconds`** (env `MICOLD_COORDINATOR_RELINK_SECS`,
  default 180), carried on `CoordinatorTemplate::relink_secs` into the task's `Bounds`; CI's
  `ci/coordinator.yaml` sets 150.
