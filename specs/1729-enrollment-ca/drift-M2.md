# Drift of M2 (accepted)

Paths the plan-drift check lists as unplanned or missing, each with its reason.

- contracts/link-renew.md: not missing; it lives in `specs/1729-enrollment-ca/contracts/`
- Cargo.lock, Cargo.toml, crates/*/Cargo.toml: dependencies and test targets of T020-T031
- crates/micold-core/src/orchestrator/{announce,ca,dial,mod,revocation}.rs: T023-T027 identity from certificate, renewal and revocation source, tasks.md names the module directory
- crates/micold-core/src/protocol/{messages,version}.rs and tests (protocol_roundtrip, schema_hash): the renewal messages and the protocol 98 -> 99 bump (decisions in the ledger, M2 part 2)
- crates/micold-daemon/src/orchestrator/{enroll_http,mod}.rs, orchestrator_link/{dial,mod}.rs: T026-T030 link wiring
- packages/protocol/src/mock/index.ts, apps/client/tests/settings/daemons.test.tsx: mock protocol version export follows the bump
- docs/SUMMARY.md: T032 the CA guide's page in the book index
