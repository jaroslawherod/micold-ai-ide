# Plan drift, M1

- `crates/micold-core/src/orchestrator/audit.rs`: `AuditStore` gains a `Debug` supertrait so `ApiOptions` (derives `Debug`) can hold `Arc<dyn AuditStore>` (T003).
- `crates/micold-daemon/src/orchestrator/db/audit.rs`, `auth_http.rs` (test type): `Debug` for the implementors the supertrait requires.
- `crates/micold-daemon/tests/orchestrator/ws_drive.rs`: `open_transcript` is a read now (FR-012), so it is no longer visibility-refused; its row left the refusal list.
- `crates/micold-core/src/client_api/classify.rs`: `sample_json` is exposed under `test-support` so the daemon's `ws_roles` matrix sends a valid request of every kind (T006).
- `MISSING scripts/build-lock.sh`, `ws_users.rs`: named in task prose as a command/model, not files to change.
