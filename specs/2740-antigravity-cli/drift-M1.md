# Plan drift, M1 part A (T002, T005-T008)

Files the part-A commits touched that no task line names. The MISSING entries of
`plan-drift.sh` are T001/T003/T004/T009-T011, out of scope for part A.

- crates/micold-core/src/kube/names.rs, crates/micold-core/src/store.rs, crates/micold-daemon/src/ai_key.rs: forced by the exhaustive `match` on the new `AiCli::Antigravity` variant (T006).
- crates/micold-daemon/src/structured/backend.rs: the T008 `StructuredBackend` seam module; T008 names `structured.rs` only.
- crates/micold-core/tests/{antigravity_kind,session_kind,ai_cli_registry}.rs: test homes for the T005 tests, which land under `tests/`, not in `src/`.
- crates/micold-core/tests/structured_golden.rs and tests/fixtures/stream-json/golden/* (35 files): the T007 goldens. T007 names `crates/micold-core/src/structured/`; the characterization tests and their recorded outputs live under `tests/`.
- crates/micold-daemon/tests/{structured_backend,fake_agy}.rs and tests/fixtures/fake-agy/{agy,README.md}: test homes for T008 and T002.
- crates/micold-daemon/tests/{activity_pipeline,sandbox_real_ai_cli_sessions}.rs: exhaustive `match` on `AiCli` in test helpers, forced by T006.

Review round 1 fixes (F1, F3, F4, F5) also touched, beyond the files above:

- crates/micold-daemon/src/state.rs (`SwitchRefusal::KindRefused`) and tests/structured_switch.rs: FR-011, a switch to a kind the CLI cannot run is refused.
- crates/micold-core/src/provider.rs (`offered()`), src/mcp/tools.rs, crates/micold-daemon/src/orchestrator/directory.rs: Antigravity stays unreachable by agents and clients until T027.

CI-red fix (part 3): tests/available_here.rs, tests/cli_reason.rs, tests/mcp_tools_catalog.rs (expectations now `provider::offered()`, not `AiCli::ALL`) and crates/micold-daemon/tests/fake_agy.rs (`// unix-only:` reason line above its gate): no task line names them; they follow from T006's new variant and the `offered()` rule.
