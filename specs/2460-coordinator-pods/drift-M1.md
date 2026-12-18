# Plan drift, M1 (#2460)

Where the M1 code differs from plan.md and tasks.md, and why each is accepted.

- **Protocol version 118, not 117.** #2452 (daemon facts) took 117 on origin/main before this milestone merged;
  the state-area messages are 117 → 118 in `version.rs`, `tests/schema_hash.rs` and `tests/protocol_roundtrip.rs`.
- **Pending area removals are sent once per link from `directory.rs`, not from `link.rs`'s `linked`.**
  `report_link`'s `linked` notification reaches only the provisioning service of a provisioned daemon; the per-link
  loop `migrate_linked` already used sees every daemon. It is shared as `InProcess::on_each_link`; the
  orchestrator runs `remove_areas_linked` beside `migrate_linked` (plan *Project Structure* and T012 amended).
- **`CoordinatorRuntimeView.state` has `not_started`** for a created coordinator with no runtime row yet (M1 inserts
  the row on the first start; M2's `CoordinatorHooks::created` inserts it at creation). contracts/coordinator-api.md
  amended.
- **Core `orchestrator/coordinator_pod.rs` holds only `Placement` and `PodState` in M1**, the store's column types;
  `step`, `Observation` and `Bounds` are M2 (T015 to T017).
- **`ledger_mirror` in `briefing.rs`**: the `ledger.md` text (FR-017) is rendered beside the briefing from the same
  daemon-free `UnitRecord`s. Units are attributed to a created coordinator only from M2 (R8), so in M1 the mirror
  says there are none.
- **No `scripts/e2e-inventory.txt` rows for C1 to C3.** The registry covers the `kube-prod-e2e` matrix
  (`prod`, `local`, `upgrade`) and `scripts/tests/e2e-inventory.test.sh` fails a row in any other shard; C1 to C3
  run in the `kube-e2e` job's `provisioner` shard (`MICOLD_E2E_PROVISIONER=1`), like #1957's provisioner steps,
  which have no rows either.
- **C2 accepts `occupied` for the start after the restart.** A daemon restart restores the coordinator session
  (Principle II), which still holds the area; the answer has no `area_created` field (the client view names no
  daemon-side detail), so the step checks the files and the history instead, and that a further start is `occupied`.
- `crates/micold-core/src/mcp/tools.rs`: the user-only test now lists the three new request names (no tool).
- `crates/micold-daemon/tests/orchestrator/ws_coordinators.rs`: `register` made `pub(crate)` for the runtime tests.
