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
- **The `Project.area` field (T002) and migration 0019's wiring touch files the plan does not name.** Every
  `Project { .. }` struct literal gains `area: None`, and the store and test fixtures with it:
  `crates/micold-core/src/{depth,store,workspace}.rs`, `crates/micold-core/src/orchestrator/list_merge.rs`,
  `crates/micold-core/src/ssh/remote_path.rs`, `crates/micold-core/tests/{daemons_bindings,pane_layout_store,
  protocol_roundtrip,session_kind,session_store,store_fault_isolation,store_issue_source,store_roundtrip,
  store_terminal_mode}.rs`; the daemon's `lib.rs` (the `state_area` module), `migration_files.rs` (0019),
  `orchestrator/tokens.rs` (the runtime store on `TokenService`), `tests/main.rs`, `tests/orchestrator/main.rs`
  (the new test modules) and `tests/settings/catalog_adoption.rs` (a `Project` literal). Mechanical, no behaviour.
- **Review A round 1 fixes beyond the plan.** (F1) The three link messages are the orchestrator's alone: the daemon
  serves them only on its link (`server::Origin`), and the orchestrator ends a client's conn that relays one
  (`routing::ORCHESTRATOR_ONLY`); contracts/link-protocol.md *Who may send them*. (F2) A lost worktree of an area
  with history is added again, not the repository removed; the area's worktree refuses the user's worktree
  create, delete, rename, include and exclude like its project's add, remove and rename. (F3) The orchestrator
  records the area row before it asks the daemon to start. (F4, F5) A start is refused `running_elsewhere` while
  the coordinator runs on another daemon, and `removed` while it is `removing`; contracts/coordinator-api.md
  amended. (F6) Area creation, repair and removal are serialised per daemon (`state_area::SHAPING`).

## Files the plan does not name, in full (plan-drift.sh reads full paths)

This file is `drift-M1.md`, the record the drift check reads.

- `Project.area` literals (T002), mechanical `area: None`, no behaviour:
  `crates/micold-core/src/depth.rs`, `crates/micold-core/src/store.rs`, `crates/micold-core/src/workspace.rs`,
  `crates/micold-core/tests/daemons_bindings.rs`, `crates/micold-core/tests/pane_layout_store.rs`,
  `crates/micold-core/tests/protocol_roundtrip.rs`, `crates/micold-core/tests/session_kind.rs`,
  `crates/micold-core/tests/session_store.rs`, `crates/micold-core/tests/store_fault_isolation.rs`,
  `crates/micold-core/tests/store_issue_source.rs`, `crates/micold-core/tests/store_roundtrip.rs`,
  `crates/micold-core/tests/store_terminal_mode.rs`, `crates/micold-daemon/tests/settings/catalog_adoption.rs`.
- Wiring of the new modules and the runtime store: `crates/micold-daemon/src/lib.rs`,
  `crates/micold-daemon/src/migration_files.rs`, `crates/micold-daemon/src/orchestrator/tokens.rs`,
  `crates/micold-daemon/tests/main.rs`, `crates/micold-daemon/tests/orchestrator/main.rs`.
- Migration 0019 (T005, the runtime and area tables), one file per backend and its upgrade fixture:
  `crates/micold-daemon/migrations/sqlite/0019_coordinator_runtime.sql`,
  `crates/micold-daemon/migrations/postgres/0019_coordinator_runtime.sql`,
  `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0019.sql`,
  `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0019.sql`.
- `crates/micold-core/src/orchestrator/coordinator_pod.rs`: `Placement` and `PodState` (see above).
- Review A F1, orchestrator-only link messages and their tests: `crates/micold-core/src/protocol/routing.rs`
  (`ORCHESTRATOR_ONLY`), `crates/micold-daemon/src/orchestrator/client.rs` (ends a client conn that relays one),
  `crates/micold-daemon/src/orchestrator_link/virtual_conn.rs` (the relay refuses them),
  `crates/micold-daemon/tests/orchestrator_route/refusals.rs` and `crates/micold-daemon/tests/support/conn.rs`
  (the refusal tests and their helper).
- `packages/protocol/src/generated/client-api.ts`: regenerated for the new client messages (T012).
- Review A round 2 F1: the coordinator's running daemon is recorded in the runtime row's `instance`
  (placement `none`), and `running_elsewhere` compares it, not the recorded areas: a failed first start elsewhere
  leaves an area row but no session. `instance` stays the pod's daemon for M2's dedicated placement.
