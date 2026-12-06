# Tasks: Built-in CA, enrollment tokens and CSR, short-lived certificates, renewal, revocation

**Input**: `specs/1729-enrollment-ca/` — plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: mandatory (Constitution I). Each test task is written first and must fail before its
implementation task.

Format: `- [ ] T### [P] [US#] description (path)`. `[P]` = parallel-safe (different files, no
dependency on an unfinished task).

## Phase 1: Setup

- [x] T001 Add `rcgen` 0.14.11 (`pem`, `x509-parser`, `ring`), `x509-parser` 0.18.1, `rustls` 0.23.48, `tokio-rustls` 0.26.6 (ring provider) to the workspace and to `micold-core` / `micold-daemon` `Cargo.toml`; add feature `test-support` to `micold-core` (dev-dependency only, research R5)
- [x] T002 [P] Create empty modules `crates/micold-core/src/orchestrator/ca.rs` and `enroll.rs`, wired into `orchestrator/mod.rs`

## Phase 2: Foundational (CA and store, blocks every story)

- [x] T003 [P] Failing unit tests in `crates/micold-core/src/orchestrator/ca.rs`: P-256/P-384/Ed25519 CSR signs into a cert chaining to the CA with exactly one `urn:micold:daemon:<wire id>` URI SAN (optional `urn:micold:tenant:<id>` SAN when a tenant is set) and a unique 128-bit serial; RSA CSR → `unsupported_key`; tampered CSR → `bad_csr_signature`; garbage → `malformed_csr`; not_before = now − 60 s; `CertLifetime` refuses < 1 h and > 7 d, default 24 h (FR-001, FR-002, R2–R5)
- [x] T004 Implement `CertificateAuthority`, `BuiltinCa`, `ValidCsr::parse`, `CertLifetime` (+ `unchecked_for_tests` behind `test-support`), `Issued`, `CaError` in `crates/micold-core/src/orchestrator/ca.rs` per contracts/ca.md
- [x] T005 Failing test (after T004, same file): `FakeCa` (fixed serial sequence) swapped in for `BuiltinCa` leaves service behaviour unchanged (FR-001) in `crates/micold-core/src/orchestrator/ca.rs` tests
- [x] T006 [P] Failing daemon integration test `crates/micold-daemon/tests/ca_files.rs`: first start creates `<data_dir>/ca/` 0700 with `ca.key` 0600 and `ca.crt`; second start loads the same CA (same `ca_sha256`); server cert reissued within last third of lifetime (FR-004)
- [x] T007 Implement `crates/micold-daemon/src/orchestrator/ca_files.rs` (load/create CA and server cert, modes, fingerprint)
- [x] T008 Failing store tests (before T009's migration) (both `MemoryAuthStore` and SQL, sqlite + postgres) for `enrollments`, `revoke_enrollment`, `redeem_enrollment_issuing`, `enrolled_daemon(s)`, `revoke_daemon`, `revoked_since`, `record_renewal` in `crates/micold-daemon/tests/orchestrator_store_enroll.rs` and core `auth.rs` tests
- [x] T009 Migration `NNNN_enrollment_ca.sql` for sqlite and postgres in `crates/micold-daemon/migrations/{sqlite,postgres}/` (enrollments: token_id backfill + label, bound_daemon_id, revoked_at; new `enrolled_daemons`; index `cert_revocations(tenant_id, revoked_at)`), numbered by research R10; upgrade fixture `tests/fixtures/orchestrator/{sqlite,postgres}/v<NNNN-1>.sql`; update migration-count tests
- [x] T010 Extend `AuthStore`, `NewEnrollment`, `EnrollmentRow`, `MemoryAuthStore` in `crates/micold-core/src/orchestrator/auth.rs` and the SQL impl in `crates/micold-daemon/src/orchestrator/db/auth.rs`

## Phase 3: User Story 1 — Enroll a daemon with a one-time token (P1) 🎯 MVP

- [x] T011 [P] [US1] Failing core tests for `EnrollmentService::{create, list, revoke_token, enroll}` over `MemoryAuthStore` + fake clock: secret ≥ 128 bits stored as hash only, ttl 300..=86400 default 3600, spent/expired/revoked/unknown refused distinctly, bound id vs CSR subject (`id_mismatch`), fresh id when unbound, `used_by_daemon` recorded, weak CSR leaves token unspent, audit rows without the token (FR-005..FR-009) in `crates/micold-core/src/orchestrator/enroll.rs`
- [x] T012 [US1] Implement `EnrollmentService` create/list/revoke_token/enroll and `EnrollRefusal` in `crates/micold-core/src/orchestrator/enroll.rs`
- [x] T013 [P] [US1] Failing daemon integration test: 100 concurrent redeems of one token → exactly 1 success, on sqlite and postgres (FR-007, SC-004) in `crates/micold-daemon/tests/enroll_race.rs`
- [x] T014 [P] [US1] Failing integration test `crates/micold-daemon/tests/enroll_http.rs`: real rustls on loopback, `POST /v1/enroll` 200 shape, 400/403/409 mapping, 16 KiB body cap, 10 failures/IP/min → 429, reply never echoes token (contracts/enroll-http.md)
- [x] T015 [US1] Implement HTTPS listener `crates/micold-daemon/src/orchestrator/enroll_http.rs` and config keys `--enroll-listen`, `--public-url`, `--cert-lifetime` in `src/orchestrator/config.rs`
- [x] T016 [P] [US1] Failing tests for `micold-daemon enroll`: key generated locally 0600, only CSR sent, `--ca-sha256` pins and stores `ca_pem` after hash check, server from another CA refused (FR-003, FR-010, FR-017, SC-006 enroll) in `crates/micold-daemon/tests/enroll_cli.rs`; config parsing of `ca_file`/`ca_sha256`/`key_file`/`cert_file`/`token_file`/`enroll_url` paths in `config_wiring` (FR-018)
- [x] T017 [US1] Implement `crates/micold-daemon/src/enroll.rs` subcommand and the daemon config keys
- [x] T018 [P] [US1] Scan test: API replies after create, captured logs and audit rows contain no `mce_` token or `PRIVATE KEY` (FR-004, SC-005) in `crates/micold-daemon/tests/enroll_secret_scan.rs`
- [x] T019 [US1] User guide: enrollment section in `docs/user-guide/remote-daemons.md` and new keys in `docs/user-guide/daemon-configuration.md`

## Phase 4: User Story 2 — Certificates renew without a restart (P1)

- [x] T020 [P] [US2] Failing core tests for `renew`: new serial same id, expired cert → `cert_expired`, `LinkIdentity` only from check calls; 10-min `unchecked_for_tests` cycle on fake clock (FR-011, FR-012, SC-002) in `enroll.rs`
- [x] T021 [US2] Implement `EnrollmentService::renew` and `record_renewal` use in `crates/micold-core/src/orchestrator/enroll.rs`
- [x] T022 [P] [US2] Failing integration test over the local-socket link: `RenewRequest`/`RenewReply` frames behind capability `cert-renew`, scheduler renews at 2/3 lifetime with backoff while orchestrator down, cert files swapped, link and sessions kept (SC-002) in `crates/micold-daemon/tests/link_renew.rs`
- [x] T023 [US2] Link frames in the orchestrator link protocol (`crates/micold-daemon/src/orchestrator/link.rs`) and scheduler `crates/micold-daemon/src/orchestrator_link/renew.rs`

## Phase 5: User Story 3 — Revoke a daemon (P1)

- [x] T024 [P] [US3] Failing core tests in `crates/micold-core/src/orchestrator/enroll.rs`: `revoke_daemon` revokes every unexpired serial and sets revoked_at atomically, audited with reason; revoked id/serial refused at connect and renew; single revoked serial while another valid; new enrollment gets a new id (FR-013..FR-015)
- [x] T025 [US3] Implement `revoke_daemon`, `RevocationWatch` and `RevocationSource` on `EnrollmentService` (micold_core::orchestrator::revocation::RevocationSource, see contracts/link-renew.md) (broadcast + 2 s `revoked_since` poll) in `enroll.rs`
- [x] T026 [P] [US3] Failing integration test: two orchestrator instances on one SQLite file; revoke on A closes the local-socket link on B within 5 s and later connect/renew refused (SC-003) in `crates/micold-daemon/tests/revoke_disconnect.rs`
- [x] T027 [US3] Hub subscribes to `RevocationWatch` and closes the link (`crates/micold-daemon/src/orchestrator/hub.rs`); user guide revoke section in `docs/user-guide/remote-daemons.md`

## Phase 6: User Story 4 — The daemon pins the CA; the certificate decides identity (P1)

- [x] T028 [P] [US4] Failing core tests in `crates/micold-core/src/orchestrator/enroll.rs` for `check_connect` (R12): chain, expiry, exactly one `urn:micold:daemon:` URI SAN, optional tenant SAN must match, known unrevoked serial, wrong-key signature / replayed nonce / nonce older than 30 s refused, `bad_identity` for wrong or missing SAN; `check_connect_tls` and `RevocationSource::is_revoked` (revoked daemon or hex serial → true)
- [x] T029 [US4] Implement `check_connect`, `check_connect_tls`, `LinkIdentity` in `enroll.rs`
- [x] T030 [P] [US4] Failing integration test: `CertChallenge`/`CertProof` at connect on the local socket; announcement as `d2` from cert `d1` ignored, logged and audited; daemon refuses renewal/link to a server of another CA (FR-016, FR-017, SC-006) in `crates/micold-daemon/tests/link_identity.rs`
- [x] T031 [US4] Wire challenge frames and identity-from-cert into `src/orchestrator/link.rs` / `hub.rs` and daemon side

## Phase 7: User Story 6 — Operate the CA safely (P3)

- [x] T032 [US6] New `docs/user-guide/orchestrator-ca.md`: backup, restore, key loss, rotation (FR-023, quickstart §C)

## Phase 8: User Story 5 — Manage enrollment tokens in the web client (P2)

- [x] T033 [P] [US5] Failing daemon client-API tests (Owner/Operator/Viewer) for `createEnrollmentToken`, `listEnrollmentTokens`, `revokeEnrollmentToken` (`not_pending`), `revokeDaemon`, `listDaemonDetails.cert`; create reply fields `url`, `enroll_url`, `ca_sha256`, `command`, `config_line` (FR-019, FR-020, FR-022) in `crates/micold-daemon/tests/client_enroll_api.rs`
- [x] T034 [US5] Implement in `src/orchestrator/enroll_api.rs` (requests served from `ws.rs` and `directory.rs`; `client.rs` is the unrelated link client), `may_manage_enrollment` in `authz.rs`; wire types in `crates/micold-core/src/client_api/messages.rs`; protocol types in `packages/protocol/src/api.ts`
- [x] T035 [P] [US5] Failing vitest (FR-021) in `apps/client/tests/components/CopyField.test.tsx` and `apps/client/tests/settings/EnrollmentTokens.test.tsx` for `CopyField` (clipboard + fallback) and `EnrollmentTokens` (token once, states, revoke, non-Owner sees no controls, cert state + renewing hint)
- [x] T037 [P] [US5] Failing mock Playwright spec, written before T036, (Chromium, Firefox, WebKit) for the token flow and Polish strings in `apps/client/e2e/enrollment.spec.ts`
- [x] T036 [US5] (FR-021) Implement `apps/client/src/components/CopyField.tsx` and `apps/client/src/features/settings/EnrollmentTokens.tsx` in the DaemonConnections section, dialog slot for #2142; strings in `apps/client/src/i18n/{en,pl}.json`
- [x] T038 [US5] Stack/kind e2e spec (written failing with T037, passes after T036): create token, enroll a daemon, it appears ≤ 10 s (SC-001, SC-007) in `apps/client/e2e/stack/enrollment.spec.ts` (stack in process mode, `scripts/local-stack.sh` with `MICOLD_LOCAL_ENROLL_PORT`)
- [x] T039 [US5] User guide: web token management in `docs/user-guide/remote-daemons.md`

## Phase 9: Polish

- [x] T040 Walk quickstart §A–§C and record results in `quickstart.md` — results recorded in quickstart.md (close unit)

## Dependencies

Setup → Foundational → US1 → US2 → US3 → US4; US6 docs after US3; US5 after US1–US4. Tests precede
their implementation task in every phase.

## Implementation Strategy

MVP = M1 (CA core + enrollment, US1). Then renewal/revocation/identity (US2–US4, US6), then the
client API and web (US5). Polish T040 changes no code: left to the close unit.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — CA core and token enrollment 🎯 MVP

- **Tasks**: T001–T019
- **Deliverable**: `micold-daemon enroll` with a token from the service receives a CA-signed certificate over the HTTPS enrollment endpoint; a reused, expired or revoked token is refused.
- **Satisfies**: US1 acceptance scenarios 1–6; FR-001..FR-010, FR-017 (enroll), FR-018; SC-004, SC-005
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test enroll_http --test enroll_race --test enroll_cli --test enroll_secret_scan --test ca_files --test orchestrator_store_enroll`; `scripts/build-lock.sh cargo test -p micold-daemon migrat` (migration-count tests); `mise run test-core`
- **Depends on**: —
- **Tier**: full

Story US1 has 9 tasks, but plan M1 (CA + store) and M2 (enrollment) are merged here because
Setup/Foundational alone has no observable deliverable (milestones rule 1).

### M2 — Renewal, revocation and identity from the certificate

- **Tasks**: T020–T032
- **Deliverable**: over the local-socket link a daemon renews without dropping the link, a revoke closes its link within 5 s on every replica, and identity comes only from the verified certificate; CA operations doc published.
- **Satisfies**: US2 scenarios 1–3, US3 scenarios 1–4, US4 scenarios 1–3, US6 scenarios 1–2; FR-011..FR-017, FR-023; SC-002, SC-003, SC-006
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test link_renew --test revoke_disconnect --test link_identity`; `mise run test-core`
- **Depends on**: M1
- **Tier**: full

13 tasks kept together: US2–US4 share the link frames and `LinkIdentity`, and splitting renewal from
revocation would ship a renew path that ignores revocation.

### M3 — Client API and web token management

- **Tasks**: T033–T039
- **Deliverable**: an Owner creates, lists and revokes tokens and revokes daemons in Settings → Daemons (en, pl), sees each daemon's certificate state, and a stack/kind daemon enrolls and appears within 10 s.
- **Satisfies**: US5 scenarios 1–5; FR-019..FR-022; SC-001, SC-007
- **Verify**: `mise run client-e2e`; `scripts/build-lock.sh cargo test -p micold-daemon --test client_enroll_api`
- **Depends on**: M1, M2
- **Tier**: full

## Phase 10: TDD remediation

Added by `/speckit.tdd.verify` (verdict FAIL, `tdd/verification.md`). The feature is not done until T041 and T042 are cleared.

- [x] T041 [US4] Finding 2 (HIGH): add a core test where the store's `is_revoked` and `enrolled_daemon` error, asserting `RevocationSource::is_revoked` is `true` and `check_connect_tls` is `Refused`/`Revoked` (`crates/micold-core/src/orchestrator/enroll.rs:837-846`, test near `:1623`); prove with `scripts/build-lock.sh cargo test -p micold-core --lib orchestrator::` and with the mutant `unwrap_or(true)` to `unwrap_or(false)` now failing — done: `a_store_that_cannot_answer_counts_the_certificate_as_revoked` (core `fail_serial_lookups` hook); the `unwrap_or(false)` mutant now fails it
- [x] T042 Finding 1 (HIGH): write `tdd/test-list.md` and `tdd/cycle-log.md` for this feature from the 19 test tasks, marking each behavior `TEST_AFTER` honestly (no invented red); for any behavior added from here on (T041, T043-T044) record the real red command and output before the fix; proof: `/speckit.tdd.verify specs/1729-enrollment-ca` lists no behavior without a recorded class — done: tdd/test-list.md and tdd/cycle-log.md, all 19 behaviors TEST_AFTER; T041/T043 recorded with their mutant runs
- [x] T043 Finding 3 (MED): pin the 30 s nonce rule with literals, 30 s accepted and 31 s refused (`enroll.rs:1608-1612`); prove with the `NONCE_TTL_SECS` 30-to-3000 and `<`-to-`<=` mutants failing — done: `a_nonce_is_answerable_for_thirty_seconds_and_not_a_second_longer`; the `NONCE_TTL_SECS` 3000 mutant now fails it
- [x] T044 Finding 4 (MED): assert the 16 KiB cap with `16 * 1024` literals instead of the imported `MAX_BODY` (`crates/micold-daemon/tests/enroll_http.rs:6,96-102`); proof: `scripts/build-lock.sh cargo test -p micold-daemon --test enroll_http` and the 160 KiB mutant failing — done: `enroll_http.rs` pins `16 * 1024`; `enroll_http` 5/5
- [ ] T045 Finding 5 (MED): run the postgres cases once and record the result: `MICOLD_TEST_POSTGRES_URL=<url> scripts/build-lock.sh cargo test -p micold-daemon --test enroll_race --test orchestrator_store_enroll` (7 tests were ignored)
- [ ] T046 [P] Finding 6 (MED): replace the fixed sleeps with `eventually`-style waits on the condition (`link_renew.rs:93,123,170`, `revoke_disconnect.rs:32,78`, `link_identity.rs:27`); proof: `scripts/build-lock.sh cargo test -p micold-daemon --test link_renew --test revoke_disconnect --test link_identity` green, three runs in a row
- [ ] T047 [P] Findings 7, 8 (LOW): pin the protocol version in `apps/client/tests/settings/daemons.test.tsx:36` with a literal or drop the check, and assert the issued certificate's subject SAN at `enroll.rs:1069`; proof: `scripts/build-lock.sh cargo test -p micold-core --lib orchestrator::enroll` and the client jest run
- [ ] T048 Run the web and e2e checks this audit could not: `mise run client-e2e` and the jest files for `EnrollmentTokens`, `CopyField`, `clipboard`, `refusal-reasons`; record results in `tdd/verification.md` re-run
