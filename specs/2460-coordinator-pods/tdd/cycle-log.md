# Cycle Log: #2460 M1 — a coordinator's state area on a daemon

Append only. Newest last. Each entry's `red` is the evidence that the test failed before the code that makes it
pass. Where the red was shown by mutation (the code was written with the test), the entry says so.

## Cycle 1 — T001 to T004 (core: area tag, briefing, protocol)

- tests: `micold-core` `coordinator_area_tests`, `briefing` unit tests, `--test main` (protocol round trip).
- red: not recorded; the part-1 unit logged only its gates. These are data and rendering tests of new types.
- green: `cargo test -p micold-core --lib` and `--test main` pass (two root-only settings failures, unrelated).

## Cycle 2 — T007 (state area: create, commit, remove)

- red: against a `todo!()` stub of `StateArea`: 8 failed.
- green: `state_area.rs`; `--lib`, `--test main` pass.

## Cycle 3 — T009 (one coordinator session per area; the area is not the user's project)

- red **by mutation**: the test was written with the code. With the `Occupied` refusal and the area-identity
  filter removed, 2 failed; restored.
- green: `--test one_session_per_worktree` 36 passed.

## Cycle 4 — T005 (runtime store, migration 0019)

- red: against `todo!()` stubs of the store: 2 failed.
- green: `--test orchestrator coordinator_runtime_store` passes.

## Cycle 5 — T011 (start, read, remove over `/api/ws`)

- red **by mutation**: the test was written with the code. With the implicit-coordinator refusal and the pending
  removal's send removed, 2 failed; restored.
- green: `--test orchestrator ws_coordinator_runtime` passes.

## Cycle 6 — review A and B round 1 fixes

- tests: `micold-core` `routing::tests::the_state_area_requests_are_orchestrator_only_and_nothing_else_is`;
  `micold-daemon` `state_area::tests::{a_lost_worktree_is_added_again_and_the_history_kept,
  concurrent_ensures_make_the_area_once}`; `one_session_per_worktree`
  `the_state_area_requests_are_refused_off_the_orchestrator_link` and the area-project test extended with the
  worktree requests; `orchestrator` `ws_coordinator_runtime::{an_area_made_by_a_failed_start_is_recorded_and_removed,
  a_running_coordinator_is_not_started_on_another_daemon, a_coordinator_being_removed_is_not_started}`;
  `orchestrator_route` `refusals::a_clients_state_area_request_is_not_relayed`.
- red: core predicate against a stub returning `false`: 1 failed. Daemon, before the fixes: `state_area` 2 failed,
  `one_session_per_worktree` 2 failed, `ws_coordinator_runtime` 3 failed (the three new ones). The relay test with
  the relay's check disabled: 1 failed (no end within the timeout).
- green: all of them pass with the fixes (`state_area` 4, `one_session_per_worktree` 37, `ws_coordinator` 15,
  `orchestrator_route` 24 passed).

## Cycle 7 — review A round 2 F1 and review B round 2 F1

- test: `orchestrator` `ws_coordinator_runtime::a_failed_start_elsewhere_does_not_block_a_restart_where_it_runs`
  (start on d2 fails `occupied`, start on d1 succeeds, a second start on d1 is not `running_elsewhere`).
- red: before the fix, the second start on d1 was refused `running_elsewhere` (1 failed).
- green: the runtime row's `instance` holds the daemon the session runs on and `startable()` compares it, not the
  recorded areas; `ws_coordinator` 16 passed. Review B F1: `plan-drift.sh specs/2460-coordinator-pods M1` exits 0.

## Cycle 8 — M2 T015/T016 (core `coordinator_pod::step`)

- test: `micold-core` `orchestrator::coordinator_pod::tests` (18): create from a deleting template, unread template
  waits, `keep` fails with no attempt, missing template counts, `running` only after link plus session answer, enrol
  timeout removes and counts, 3 failed attempts end `failed` with exactly 3 creates, listener-not-running resumed
  uncounted, interrupted start taken over uncounted, 600 s series window, `start_coordinator` reset, `none`
  placement left alone, cause keys.
- red: against `step` = `todo!()`: 14 failed, 4 passed (the type-only tests).
- green: `cargo test -p micold-core --lib coordinator_pod`: 18 passed. `RuntimeRow` is now core's `PodRecord`
  (one type, re-exported by `db/coordinator_runtime.rs`).

## Cycle 9 — M2 T017 (template read, enrol bound)

- test: `micold-daemon` `crd_provisioner::a_coordinator_start_reads_the_template_retention_and_refusal`
  (none is `Missing`, `delete` is `Ready`, `keep` is `Keep`, a refused coordinator entry is `Missing`, API down is
  `NotRead`) over the new `FakeTemplates`; `config::tests::the_chart_sets_the_crd_enrol_bound_and_a_bad_value_keeps_the_default`.
- red: `cargo test -p micold-daemon --test crd_provisioner a_coordinator_start_reads` against `read_template` =
  `todo!()`: "panicked at crates/micold-daemon/src/orchestrator/provisioning/crd.rs:205:5: not yet implemented".
  Config test before the env was parsed: "assertion `left == right` failed left: 120 right: 30".
- green: `read_template` maps the `TemplateApi` answer; `KubeTemplates` beside `KubeInstances`;
  `MICOLD_PROVISION_CRD_ENROL_SECS` parsed into `crd_enrol_secs` and passed as `CrdBounds::enrol`; chart
  `provisioner.crd.enrolSeconds` (values, schema, deployment env). `crd_provisioner` 11 passed, `orchestrator::config`
  30 passed. Refactor: none needed.

## Cycle 10 — M2 T019 part (the start task over `PodPorts`)

- test: `micold-daemon` `orchestrator::coordinator_pods::tests` (5, fake ports): one instance per create and
  `running` only after link plus session; a never-enrolling image ends `failed` after exactly 3 instances, each
  removed; `keep` fails with no instance; listener-not-running resumes the same row uncounted; an unread template
  waits and a coordinator without a runtime row ends the task.
- red: `cargo test -p micold-daemon --lib coordinator_pods` against `tick` = `todo!()`: 5 failed, "panicked at
  crates/micold-daemon/src/orchestrator/coordinator_pods.rs:51:5: not yet implemented".
- green: `tick` observes (template only with no instance, row and link otherwise), applies `step`, performs the
  effects (the row recorded before it starts; a session answer re-steps to `running`); 5 passed. Refactor: none.
- notes: T018's full-stack test (`tests/orchestrator/coordinator_pods.rs`, `FakeInstances`, store reopen,
  attribution) and the real adapter are not written yet; T018 and T019 stay open (handover).

## Cycle 11 — M2 T019 rest, T020/T021 server side (part 3)

- test: `coordinator_pods::tests::a_daemon_that_refuses_the_session_is_a_bounded_failed_attempt` (the gap part 2
  named: a refused session start was retried on every tick with no bound); `classify` gains `start_coordinator`
  (write, no daemon); `tests/provisioning_client_api.rs`
  `a_coordinators_daemon_is_refused_to_the_owner_and_shows_its_coordinator` (T020: stop, remove, replace, start,
  edit refused `coordinator_owned` naming the coordinator; the row lists `coordinator {id, name, state, cause}`;
  another row is still the owner's).
- red: T020 by mutation (the `acted_on` refusal disabled): 1 failed at provisioning_client_api.rs:388. The refused
  session test was written with the fix, not run red first (the old arm only logged, so the loop of 20 ticks
  never reaches `failed`). Its red was run in review round 1 (Review B F4) by mutation, the logging-only arm put
  back: `a_daemon_that_refuses_the_session_is_a_bounded_failed_attempt ... FAILED` at coordinator_pods.rs:435,
  `left: Starting, right: Failed`.
- green: a refused session start is a failed attempt (`coordinator.pod.failed`, detail names the refusal), the
  instance removed; 6 lib tests, classify 27, provisioning_client_api 7 passed.
- code: `coordinator_hooks.rs` (`CoordinatorHooks`, `DedicatedPods` = `PodPorts` adapter, `Owners`),
  `coordinator_runtime::{start_in_area, write_mirror, restart}`, `TokenService::set_coordinator_hooks` and the one
  call after `create_coordinator`'s audit, `start_coordinator` request (core + ws), `NewUnit::for_coordinator` and
  `record_unit` attribution through `SqlCoordinatorRuntimeStore::dedicated_on`, `ProvisioningService`
  `set_owners`/`set_coordinator_template`/`row`/`insert`/`notify_changed`, wiring in `orchestrator/mod.rs`.

## Cycle 12 — M2 T018 full stack (part 4)

- test: `tests/orchestrator/coordinator_pods.rs` over a new rig, `Api::start_provisioning_in` →
  `orchestrator::run_configured_with_provisioning` (tokens, provisioning and `DedicatedPods` on one SQLite store,
  `ApiOptions::pod_poll` 50 ms): `a_created_coordinator_runs_on_its_own_daemon_after_link_and_session` (one
  instance, `dedicated`/`starting` until the daemon with the row's id links, then `running` with session and
  briefing in its area; project cloned by URL from a local bare repository; a structured session there is a unit of
  the coordinator; the runtime row after a stop is `dedicated`/`running` on that instance),
  `a_never_enrolling_image_ends_failed_after_exactly_three_instances` (`coordinator.pod.not_enrolled`, 3 attempts,
  3 starts and no fourth), `without_a_template_no_dedicated_daemon_is_made` (US1.4).
- red: by mutation (the `hooks.created` call in `create_coordinator` dropped): 2 failed ("a provisioned daemon:
  nothing within 20s", "the coordinator's runtime: nothing within 20s"); US1.4 stays green, as it should. The
  first green run also caught a wrong expectation of the test: the wire cause is the key
  `coordinator.pod.not_enrolled` (data-model.md), not `not_enrolled`.
- green: 3 passed in 1.4 s. Refactor: `ws_support::api_listener` shared by the three `Api` starts.

## Cycle 13 — M2 review round 1 fixes (part 5)

- test: `coordinator_runtime_store::a_conditional_put_writes_only_over_the_expected_state` (A F1, A F2) and
  `a_removed_coordinator_owns_no_daemon` (A F5, B F1); lib `coordinator_pods::tests::`
  `a_coordinator_removed_under_a_tick_stays_removed_and_its_new_instance_goes` (A F1),
  `an_instance_that_cannot_be_recorded_is_removed_unstarted_and_made_again` and
  `a_record_not_stored_is_stored_before_the_session_is_started_again` (A F3),
  `an_unread_template_at_insert_uses_up_no_attempt_and_a_refused_row_does` (A F4); full stack
  `tests/orchestrator/coordinator_pods.rs`: `a_failed_coordinator_is_not_started_where_no_daemon_can_be_made` (A F6),
  `two_coordinators_each_run_on_a_daemon_of_their_own` (B F3, US1.2), and US2.3 on the wire (B F2): the
  never-enrolling test starts the failed coordinator again on a fixed image (`starting`, attempts 0, a fourth
  instance, a second start refused `not_failed` "starting"), the running one is refused `not_failed` "running",
  the template-less one `no_dedicated_pod`, then `removed`.
- red: store 2 failed (`put_if` a `todo!()` stub at coordinator_runtime.rs:96; `dedicated_on` answered the removed
  row, coordinator_runtime_store.rs:220). Lib: the new `PodPorts` types (`save` → `bool`, `InsertFailure`) with the
  old behaviour (saves' results dropped, a transient insert counted): 4 failed (`Stored(.. instance: inst-1 ..)`
  not `Ended`; `(Some("inst-1"), 0)` not `(None, 0)`; `Starting` not `Running`; `(Starting, 1,
  Some("coordinator.pod.failed"))` not `(Starting, 0, None)`). A F6: 1 failed, the restart answered
  `coordinator_runtime` `starting` with no hooks installed. B F2 and B F3 cover behaviour that was there, so red
  by mutation: `hooks.restarted` dropped ("a fourth instance: nothing within 20s") and only the first created
  coordinator driven ("two provisioned daemons: nothing within 20s").
- green: `SqlCoordinatorRuntimeStore::put_if` (UPDATE … WHERE state = expected; `put` and it share one bind
  helper); `dedicated_on` skips `removing`/`removed`; `tick` saves only over `starting` (`PodPorts::save` →
  `bool`), removes an instance it could not record, ends on a removal (`Ticked::Ended`), and a record it could not
  store comes back `Ticked::Unsaved`, which `run` stores every poll before the next tick; `Ports::insert` reports
  the template, coordinator or service not read as `InsertFailure::Transient` (no attempt); `restart` refuses
  `pods_unavailable` with no hooks, writes `starting` only over `failed` (the loser is refused `not_failed`) and
  calls `hooks.restarted` itself. Lib coordinator_ 15, orchestrator coordinator_ 19 (+1 Postgres ignored),
  provisioning_client_api 7, client jest 157 passed. Refactor: the wire tests share `failed_coordinator`,
  `never_enrolling`, `link_bare`, `assert_refused`.

## Cycle 14 — M3 review round 1 fixes (A F1-F8, B F2)

- red (core, `cargo test -p micold-core --lib coordinator_pod`, 3 failed of 32):
  `a_started_answer_is_one_session_end_on_the_same_instance` (F7: `RemoveInstance` where `Retire` is due),
  `an_unread_row_or_link_moves_no_relink_clock` (F5: the clock started on an unread row), `a_loss_forgets_the_last_briefing`
  (F8: the last session's briefing kept).
- red (daemon, new signatures with the old behaviour stubbed: answer effects dropped, `retire` errors ignored,
  `claim` always true, `released` true when it gave up, `hosts` always true; 7 failed):
  `an_area_missing_answer_to_a_restart_retires_the_instance` (F1, B F2), `a_retire_that_cannot_remove_the_row_records_no_loss`
  (F3), `a_coordinator_is_driven_by_one_task_at_a_time` (F2), `a_row_that_stays_busy_is_not_released_and_a_gone_one_is`
  (F4), `only_a_running_or_starting_session_is_hosted` (F6), `a_restart_in_the_area_replaces_a_session_that_no_longer_runs`
  (F6: `Create(Occupied(..))` for a stopped session), `removal_stops_the_units_on_the_coordinators_pod` (F7: unit
  `Running` after the removal).
- green: core 32; daemon lib coordinator_pods/coordinator_hooks/hosts 15, config/list/coordinator_ 61;
  `--test orchestrator coordinator` 33 (+1 Postgres ignored). fmt and clippy (`-D warnings`) clean.

## Cycle 15 — M3 review round 2 fixes (A2 F1-F6, B2 F1)

- red (each test written before its fix and run on the unfixed code; 5 failed for the reason named):
  `a_third_session_end_whose_retire_fails_is_retired_again_and_ends_failed` (F2: the session restarted
  three times, `["inst-1", "inst-1", "inst-1"]`), `an_unread_row_keeps_the_coordinator_watched` (F3:
  nothing retired, the task ended on the unread row), `a_restart_gives_an_unlinked_daemon_the_whole_relink_bound_again`
  (F4: the instance replaced on the restarted orchestrator's first look), and, failing to compile for
  the missing selector, `a_replace_probe_sees_every_session_and_the_watch_only_live_ones` (F1) and
  `units_are_picked_by_coordinator_daemon_and_state` (F5, F6).
- green: daemon lib `coordinator_` 22, `hosts_tests` 2; `--test orchestrator coordinator` 34 (+1 Postgres
  ignored); provisioning_stop_remove 8, provisioning_version 6, provisioning_client_api 7. fmt and clippy
  (`-D warnings`) clean.

## Cycle 16 — CI red on PR #2752 (daemon test, kind C2, kind C7)

- red: `cargo test -p micold-daemon --test one_session_per_worktree a_coordinator_area_holds` failed
  on 007a4892e as in CI (`one_session_per_worktree.rs:1925`: `CoordinatorSessionStarted { area_created:
  false }` where the M1 test still expected `Busy` after the stop). The test was wrong against FR-009 /
  FR-018 (drift-M3.md, *CI red on PR #2752*); rewritten to assert `Busy` while live and a replacing
  session after the stop. Kind C2 and C7 cannot run here: both script expectations were wrong
  against M3 (stop asks to confirm the area session; a new area has 2 creation commits plus ledger
  mirror writes) and were reasoned from the scripts and `state_area.rs`, `list.rs`, `service.rs`.
- characterization (passes on the unchanged code, pins what C7 now reads):
  `state_area::a_new_areas_history_is_the_root_the_layout_and_ledger_writes`.
- green: `--test one_session_per_worktree coordinator` 1; `--test main state_area` 9;
  `scripts/tests/e2e-kind.test.sh`, `e2e-kind-common.test.sh` pass; `bash -n` both kind scripts; fmt
  and clippy `-p micold-daemon --lib --tests -D warnings` clean.

## Cycle 17 — M4 area backup (T033-T040)

- order: tests were written per layer before that layer's code (core T033 before T034, daemon T035
  before T036, orchestrator T037 before T038), but the red runs were not taken separately: each
  layer's tests failed to compile against the missing items until the code landed in the same
  part. Red observed on a run: `protocol_roundtrip::the_protocol_version_is_the_one_the_schema_hash_pins`
  (`left: 119, right: 118`) after the bump, the pin then moved with it.
- green: core lib `coordinator_area`, `picture_bytes_option`, `a_runtime_view_carries`,
  `the_orchestrator_announces`, `client_api` 111; core `--test main` `schema_hash client_api_vectors
  protocol_roundtrip` 91; daemon lib `area_backup orchestrator::link` 10; `--test main state_area` 12;
  `--test one_session_per_worktree area` 5; `--test orchestrator coordinator_area_backup
  coordinator_runtime_store store_migrations ws_coordinator_runtime` 54 (+3 Postgres ignored);
  `scripts/tests/e2e-kind.test.sh` 59, `e2e-kind-common.test.sh` 15; fmt and clippy
  `-p micold-core -p micold-daemon --all-targets -D warnings` clean.

## Cycle 18 — M4 review fixes (review A F1-F3, review B F1)

- red, taken against stubs before the fix (daemon lib, then `--test orchestrator`):
  - `area_backup::a_bundle_goes_in_parts_no_larger_than_the_part_size_in_order`: `a part of 10
    bytes` (stub: the whole bundle in one frame, as before).
  - `dial::tests::a_backup_part_is_written_only_when_no_other_frame_waits`: `left: [b"part",
    b"pong", b"ack"]`, `right: [pong, ack, part]` (stub: the backup queue served first).
  - `area_backups::tests::a_bundles_parts_are_joined_into_one_frame`: `left: Some(Received {..,
    size: 5, bundle: Some([1, 2]) ..})`, `right: None` (stub: each part passed through).
  - `a_bundle_over_the_cap_is_dropped`: `left: Some(.. size: 5, bundle: Some([1, 2, 3, 4, 5]))`,
    `right: None`; `a_part_that_does_not_fit_drops_the_bundle`: `past its size`, `left: Some(..
    size: 2, bundle: Some([1, 2, 3]))`; `a_notice_is_kept_only_for_a_size_over_the_cap`: `left:
    Some(.. size: 3, bundle: None)`, `right: None`.
  - `coordinator_area_backup::pending_backups_never_hold_more_than_their_budget`: `over the
    budget` (stub: no budget).
  - core `a_later_part_carries_its_offset_and_a_frame_without_one_starts_at_zero`: red by not
    compiling (no `offset` field).
- red re-taken for cycle 17's daemon behaviours, against stubs of the landed code (review B F1):
  `commits_that_keep_coming_are_sent_thirty_seconds_after_the_first` (stub: no `max_wait`; `left:
  []`, `right: ["c1"]`), `every_area_is_due_at_once_after_a_link_confirmation` (stub: `now` ignored;
  `left: []`, `right: ["c1", "c2"]`), `nothing_is_sent_when_the_verdict_lacks_the_capability` (stub:
  always enabled; `left: Some(BackupTiming ..)`, `right: None`),
  `an_area_bundle_is_handed_on_only_from_a_daemon_that_announced_the_capability` (stub: the `backup`
  guard dropped; `assertion failed: matches!(read(false, ..), Inbound::Handled)`). The other cycle 17
  behaviours (core serde, `StateArea::bundle`, dirty marks, the SQL store) keep no separate red run:
  drift-M4.md, *TDD red evidence*.
- green: daemon lib `area_backup dial::tests link::tests` 26; `--test orchestrator
  coordinator_area_backup` 7; `--test one_session_per_worktree an_area_backup` 1; `--test main
  state_area` 12; core lib `coordinator_area_bundle` 3; core `--test main` all but two settings
  tests that fail as root only (chmod, unrelated); fmt and clippy `-p micold-core -p micold-daemon
  --all-targets -D warnings` clean.

## M5 — area restore (T041–T048)

- red, each run before its code (or against a stub of it):
  - core `briefing`: `a_restored_area_is_named_with_its_backup_head_and_what_may_be_missing`,
    `a_gone_area_is_named_as_gone_and_starting_empty`,
    `the_briefing_after_a_loss_says_nothing_about_the_area_until_its_fate_is_known` FAILED against
    an `AreaFate::append_to` stub returning the text unchanged and the old `LOST` text;
    `routing::the_state_area_requests_are_orchestrator_only_and_nothing_else_is` FAILED (restore not
    in `ORCHESTRATOR_ONLY`); the serde tests red by not compiling (no variant).
  - daemon `--test main state_area`: the four restore tests red by not compiling (no
    `state_area::Restore`), then FAILED against a `restore()` stub returning an error.
  - daemon `--test one_session_per_worktree restore`: the three link tests FAILED, `the request is
    answered: Elapsed(())` (no server arm).
  - daemon lib `coordinator_hooks`: 4 of 7 FAILED against stubs (no require-existing start on no
    answer, `NoBackup` after a loss giving no sentence, one part of any size, `restored: false` with
    the backup's head giving none).
  - `--test orchestrator coordinator_pods::a_lost_pod_with_a_backup…` and `…a_backup_that_does_not
    _verify…` FAILED with the restore skipped in `Ports::session`.
  - not red first: `set_restore_failed` store test (red by not compiling only),
    `the_announced_capabilities_include_the_area_restore`; drift-M5.md.
- green: core lib briefing/restore/orchestrator_only 15; core `--test main` schema_hash and
  protocol_roundtrip 89; daemon `--test main state_area` 16; `--test one_session_per_worktree
  restore` 3; daemon lib `coordinator_hooks` 7; `--test orchestrator` coordinator_pods,
  coordinator_runtime_store, coordinator_area_backup, ws_coordinator 45 (+2 ignored); fmt and
  clippy `-p micold-core -p micold-daemon --all-targets -D warnings` clean.

- unit 2 (T045 rest, T047, T048):
  - red: `--test orchestrator coordinator_pods::a_failed_coordinator_started_again_gets_its_backup
    _restored` and `…a_backup_stored_before_an_orchestrator_restart_is_restored_after_it` FAILED
    (no `notes/old.md` in the new area, coordinator_pods.rs:713) with the restore skipped in
    `Ports::session` (`Restoring::NoBackup` forced); the two earlier restore tests failed with them.
  - green: `--test orchestrator coordinator_pods` 16 passed with `Ports::session` as committed;
    the shared assertions of the restored area moved into `assert_restored` (refactor, green).
  - T047 kind C7 (scripts/e2e-kind-coordinator.sh): shell, no in-process red; `bash
    scripts/tests/e2e-kind.test.sh` and `e2e-kind-common.test.sh` pass. The cluster run is CI's
    (run-e2e). T048 docs: no test.

- review round 1 fixes (review A M5 F1, review B M5 F1-F3):
  - red: daemon lib `coordinator_hooks::an_unreadable_backup_fails_the_start_and_none_stored_does_not`
    FAILED (`assertion failed: stored_backup("c1", unreadable).is_err()`) with the read extracted
    into `stored_backup` keeping the old mapping of a failed read to none.
  - green: `stored_backup` returns an error on a failed read, `Ports::restore` gives
    `Result<Restoring, String>` and `Ports::session` fails the start with it (retried next tick);
    daemon lib `coordinator_hooks` 8 passed.
  - B F2 (doc comment `InvalidInput`), F3 (`is_joining` moved into the one `impl Joining`) and F1
    (drift-M5.md entries, T045's path): no behaviour, no test.

- close unit (verification V1, the surviving `restore()` mutant):
  - test: `--test main state_area::an_area_with_a_lost_worktree_and_its_history_is_repaired_not_restored`
    (written after the code, so the red is taken by mutation).
  - red: with `|| self.has_history()` dropped at `state_area.rs:281` the test FAILED (panicked at
    tests/state_area.rs:371, `Restore::Existing` expected); source restored.
  - green: `--test main state_area::` 17 passed.
