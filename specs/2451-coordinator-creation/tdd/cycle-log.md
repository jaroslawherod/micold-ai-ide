# TDD cycle log, M1 (#2451)

Each new test failed first, for the reason shown, before its code existed (a stubbed body, a missing migration or a stub request arm).

- T001: core coordinator tests with stubbed bodies: 8 of 9 failed, e.g. a_blank_name_is_refused left Ok(NewCoordinator{name:""}) right Err(Invalid("invalid_name")); the_name_is_kept_trimmed left "  api " right "api"; a_selection_of_256...: 257 accepted (left Ok, right Err(Invalid("too_many_projects"))).
- T003: MemoryCoordinatorStore stubbed: 6 of 7 failed, e.g. set_projects_of_an_unknown_coordinator_is_not_found left Err(DuplicateName) right Err(NotFound); create/get/list cases unwrapped the stub's Err(NotFound).
- T005: the_coordinators_migration_names_the_implicit_row...: Database(SqliteError { code: 1, message: "no such column: name" }) at store_migrations.rs:465.
- T007: SqlCoordinatorStore stubbed with todo!(): 11 of 11 store tests failed with 'not yet implemented: create' (coordinators.rs:70). T009: with the store done and units.rs untouched, see next line.
- T009: ensure_coordinator_names_the_row_implicit... left ("", None) right ("implicit", None) (coordinators.rs:420).
- T011: core wire tests did not compile: error[E0599] no variant named CreateCoordinator found for enum RequestBody; error[E0422] cannot find CoordinatorRow (messages.rs:4241,4279). The MCP no-tool test passes before any code by design (nothing to build, FR-006).
- T013: service methods stubbed to Err(UnknownCoordinator) and the detail cut tail removed: 5 of 5 coordinator service tests failed, e.g. a_creation_is_audited_once...: called Result::unwrap() on an Err value: UnknownCoordinator (tokens.rs:913); the_audit_detail...: assertion failed, detail lacked the '… +N' tail.
- T010: e2e ws_coordinators with ws.rs arms answering refused 'unsupported' (stub): 6 of 7 failed, e.g. assertion left String("error") right "coordinator" at ws_coordinators.rs:92 with reply {code:refused,message:'not yet',reason:unsupported}; store-failure test left 'refused' right 'internal'.
- T016: temporarily appended '// CreateCoordinator' to protocol/envelope.rs: no_daemon_link_message_or_peer_relay_kind_carries_a_coordinator_request panicked 'envelope.rs names CreateCoordinator' (ws_coordinators.rs:309); reverted.
- T014/T015: the service tests (T013) and the e2e (T010) failed against stubs first, see T013 and T010; after the arms landed the e2e needed one test fix (the start-up sweep drops empty unplaced registry rows, so the test registers projects with a default branch).
- Existing test touched: ws_viewer.rs sends every request kind in one second and the two new kinds took it past the default burst of 100 (rate_limited at get_start_attempt); its harness now allows a burst of 1000.
