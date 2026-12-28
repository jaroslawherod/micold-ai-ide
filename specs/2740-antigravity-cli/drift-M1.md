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

## M1 part B-generic (T009-T011)

- crates/micold-core/src/structured/{event,saved}.rs, transcript/{build,entry}.rs, tests/structured_parse.rs: the `Notice` variant (D3) and its save/transcript arms.
- crates/micold-core/src/structured/acp/{mod,decode,encode,login,synth}.rs: T011 names `acp/` only.
- crates/micold-core/tests/{acp_decode.rs,fixtures/acp/README.md}: T009 home (task names `src/structured/acp/`); fixtures unverified until T001.
- crates/micold-daemon/src/structured/backend/acp.rs: T011 names `src/structured/acp.rs`; it lives beside the seam it implements.
- crates/micold-daemon/src/structured.rs, structured/backend.rs, tests/structured_backend.rs: seam grew `on_line`/`LineOutcome`/`provider_session_id`/`BackendStart`; `spawn_resuming`.
- crates/micold-daemon/tests/fixtures/fake-agy/agy: `FAKE_AGY_TAG`.

## M1 part C (merge of main, #2914 restructure)

Main moved and trimmed modules; the branch's work was re-applied at the new homes:

- core `structured/*` is now `sessions/structured/*` (incl. `acp/`), daemon `structured.rs` + `structured/backend*` are `sessions/structured.rs` + `sessions/structured/backend*`; imports of the branch's files rewritten (`sessions::{session,provider,structured}`, `workspaces::*`).
- Orchestrator create logic moved from `directory.rs` to `crates/micold-orchestrator/src/sessions/create_session.rs`: `named_provider` (offered-only lookup) and its test live there now.
- `AntigravityProvider` gained `role_prompt_args` (new trait method on main); the role-prompt test matches Antigravity.
- Dropped because main deleted the code they edited: `kube/names.rs` slug, `provision/ai_cli.rs` table filters, `structured/transcript/{build,entry}` Notice arm (transcript module gone), sandbox_real_ai_cli*.rs (tests gone), and the structured/terminal switch feature (`SwitchRefusal::KindRefused`, `structured_switch.rs` guard test). FR-011's switch guard is moot: no switch path exists on main, and `check_offered`/`SessionKind::check` still refuse a terminal Antigravity at creation. Spec FR-011 / T008 wording about the switch is stale; fix in the next docs touch.
- Not run: 2 core settings tests fail as root (unreadable-file permission), unrelated.

## M1 part C review round 1 fixes

- crates/micold-core/src/platform/client_api/content.rs: `Transcriber` renders `StructuredEvent::Notice` as a Status entry (main's transcript module that did this is gone); the wildcard is now an explicit variant list.
- crates/micold-core/src/platform/protocol/version.rs, tests/{schema_hash,protocol_roundtrip}.rs: PROTOCOL_VERSION 135 -> 136.
- crates/micold-daemon/src/platform/state.rs (`start_session_gated`) and tests/structured_default.rs: a stored record of a not-offered CLI is refused at start.
