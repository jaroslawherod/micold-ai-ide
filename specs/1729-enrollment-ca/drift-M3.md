# Drift of M3 (accepted)

Paths the plan-drift check lists as unplanned or missing, each with its reason.

- apps/client/e2e/enrollment.spec.ts: T037/T038 named `e2e/`; the web client's Playwright specs live in `apps/client/e2e` (the stack runner in `e2e/stack`)
- apps/client/e2e/stack/enrollment.spec.ts: T037/T038 named `e2e/`; the web client's Playwright specs live in `apps/client/e2e` (the stack runner in `e2e/stack`)
- apps/client/e2e/stack/stackProcess.ts: T037/T038 named `e2e/`; the web client's Playwright specs live in `apps/client/e2e` (the stack runner in `e2e/stack`)
- apps/client/src/components/CopyField.tsx: T036 (the script reads only .rs/.md/... names, so web files show as unplanned)
- apps/client/src/features/session/errors.ts: T036 (the script reads only .rs/.md/... names, so web files show as unplanned)
- apps/client/src/features/settings/DaemonConnections.tsx: T036 (the script reads only .rs/.md/... names, so web files show as unplanned)
- apps/client/src/features/settings/EnrollmentTokens.tsx: T036 (the script reads only .rs/.md/... names, so web files show as unplanned)
- apps/client/src/i18n/en.json: T036 (the script reads only .rs/.md/... names, so web files show as unplanned)
- apps/client/src/i18n/pl.json: T036 (the script reads only .rs/.md/... names, so web files show as unplanned)
- apps/client/src/platform/clipboard.ts: T036 (the script reads only .rs/.md/... names, so web files show as unplanned)
- apps/client/tests/components/CopyField.test.tsx: T035 (web test files; the script does not read .ts/.tsx names)
- apps/client/tests/i18n/refusal-reasons.test.ts: T035 (web test files; the script does not read .ts/.tsx names)
- apps/client/tests/platform/clipboard.test.ts: T035 (web test files; the script does not read .ts/.tsx names)
- apps/client/tests/settings/EnrollmentTokens.test.tsx: T035 (web test files; the script does not read .ts/.tsx names)
- crates/micold-core/src/client_api/classify.rs: T034: the new request kinds must be classified (Owner only) for the schema check
- crates/micold-core/src/orchestrator/enroll.rs: T034: service methods the API needs (revoke_pending_token, cert_states, endpoints)
- crates/micold-daemon/Cargo.toml: T033: registers the `client_enroll_api` test target
- crates/micold-daemon/src/orchestrator/enroll_http.rs: T034: the create reply needs the enrollment URL the listener was started with
- crates/micold-daemon/src/orchestrator/link.rs: bug found by the T038 stack e2e: TLS link check on the runtime thread refused every link as revoked
- crates/micold-daemon/src/orchestrator/mod.rs: T034: Detached::directory for the test, public_url into EnrollSettings
- crates/micold-daemon/tests/orchestrator_tls/tls_support.rs: regression test for the link.rs fix (a revocation source that refuses an async caller)
- packages/protocol/schema/client-api.schema.json: T034/T036: client API types, real and mock implementations, generated schema (scripts/api-types.sh)
- packages/protocol/src/api.ts: T034/T036: client API types, real and mock implementations, generated schema (scripts/api-types.sh)
- packages/protocol/src/generated/client-api.ts: T034/T036: client API types, real and mock implementations, generated schema (scripts/api-types.sh)
- packages/protocol/src/mock/index.ts: T034/T036: client API types, real and mock implementations, generated schema (scripts/api-types.sh)
- packages/protocol/src/real/RealOrchestratorApi.ts: T034/T036: client API types, real and mock implementations, generated schema (scripts/api-types.sh)
- packages/protocol/tests/api.test.ts: T034/T036: client API types, real and mock implementations, generated schema (scripts/api-types.sh)
- packages/protocol/tests/real/enrollment.test.ts: T034/T036: client API types, real and mock implementations, generated schema (scripts/api-types.sh)
- client.rs: tasks.md names the old location `client.rs`; the API is in `enroll_api.rs`, `ws.rs`, `directory.rs` (decision D7), tasks.md T034 updated
