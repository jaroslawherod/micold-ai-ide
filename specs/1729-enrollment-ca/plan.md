# Implementation Plan: Built-in CA, enrollment tokens and CSR, short-lived certificates, renewal, revocation

**Branch**: `claude/project-thread-3g0bgq` | **Date**: 2026-12-04 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1729-enrollment-ca/spec.md`

## Summary

Buy-vs-build verdict first (research R1): **build** the CA on `rcgen` behind a
`CertificateAuthority` trait; step-ca, Teleport, headscale, NetBird and Nebula are rejected as the
default because each needs a second service or replaces the link with a non-X.509 identity, which
breaks local-first single-binary operation (Principle IV). step-ca stays possible as an adapter
behind the trait. On that CA a core `EnrollmentService` issues one-time tokens, redeems a token
with a daemon-generated CSR atomically, renews over the authenticated link, revokes by daemon and
serial with a cross-replica disconnect signal, and answers the connect-time check #1730 will call.
An HTTPS enrollment endpoint, daemon `enroll` subcommand and renewal scheduler, the Owner-only
client API and the web Daemons-section token UI complete it.

## Technical Context

**Language/Version**: Rust (workspace toolchain, `rust-toolchain.toml`); TypeScript + React Native web client.

**Primary Dependencies** (new, versions checked 2026-12-04): `rcgen` 0.14.11 (features `pem`,
`x509-parser`, `ring`), `x509-parser` 0.18.1, `rustls` 0.23.48 and `tokio-rustls` 0.26.6 (ring
provider, matching the workspace's ring-only TLS). Existing: `sha2`, `base64`, `sqlx`, `tokio`,
`tokio-tungstenite`.

**Storage**: orchestrator SQL store, migration `NNNN_enrollment_ca.sql` (sqlite + postgres; NNNN = next free
number on `main` at merge, renumber rule in research R10; `main` has 0001, 0002 today); CA key and cert as owner-only files under `<data_dir>/ca/`.

**Testing**: core unit tests in `micold-core` (CA, CSR validation, service over
`MemoryAuthStore` and a fake clock); `micold-daemon` integration tests (SQL store both backends,
enrollment endpoint over real TLS on loopback, local-socket renewal and revoke disconnect);
vitest + mock Playwright for the client (Chromium, Firefox, WebKit); stack/kind e2e in `e2e/`.
Tests shorten certificates through `CertLifetime::unchecked_for_tests` (feature `test-support`,
dev-dependency only); SC-002 runs a 10-minute lifetime on a fake clock, while config accepts only
1 h..7 d (FR-002).

**Target Platform**: Linux orchestrator and daemons; web client in Chromium, Firefox, WebKit.

**Project Type**: Rust workspace (core + daemon/orchestrator binary) + web client.

**Performance Goals**: enrollment visible in the list ≤ 10 s (SC-001); revoke disconnect ≤ 5 s on
every replica (SC-003).

**Constraints**: no OpenSSL or C TLS (ring only); CA key never in SQL, log, API or audit; local
mode needs nothing else installed.

**Scale/Scope**: tens to hundreds of daemons per tenant; 100 concurrent redeems of one token (SC-004).

## Constitution Check

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS | Every milestone's tasks start with failing tests (test strategy below); CA and service are pure core, testable with a fake clock. |
| II. Multi-Session | PASS | Renewal swaps cert files without restart and keeps the link, so sessions and streams survive (SC-002); no session state added. |
| III. Worktree Integration | PASS | Not touched. |
| IV. Local-First Storage | PASS | Built-in CA, no external service; SQLite store; CA key on local disk. External CA only optional (R1). |
| V. TS + RN client, Rust core | PASS | CA/service in Rust core; client talks only through generated protocol types; refusals and token states are enums. |
| VI. Linux daemons, web reach | PASS | Mock Playwright on all three engines; clipboard fallback behind `CopyField`. |
| VII. Docs | PASS | `docs/user-guide/remote-daemons.md` (enroll, revoke), new `docs/user-guide/orchestrator-ca.md` (backup, restore, loss, rotation, FR-023), `daemon-configuration.md` keys. |
| VIII. Reusable UI | PASS | New `CopyField` in `apps/client/src/components/`, reused by #2142's pairing link; dialog built from existing primitives. |

No deviations; Complexity Tracking empty.

## Project Structure

### Documentation (this feature)

```text
specs/1729-enrollment-ca/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/ ca.md  enroll-http.md  link-renew.md  client-api.md
```

### Source Code

```text
crates/micold-core/src/orchestrator/
├── ca.rs            # new: CertificateAuthority, BuiltinCa, ValidCsr, CertLifetime (M1)
├── enroll.rs        # new: EnrollmentService, EnrollRefusal, RevocationWatch (M2, M3)
└── auth.rs          # extended AuthStore + MemoryAuthStore (M1, M2)
crates/micold-daemon/
├── migrations/{sqlite,postgres}/NNNN_enrollment_ca.sql   # new (M1), R10 numbering rule
├── tests/fixtures/orchestrator/{sqlite,postgres}/v<NNNN-1>.sql # upgrade fixture from latest existing migration (M1)
├── src/orchestrator/db/auth.rs      # SQL impl of the new store methods (M1, M2)
├── src/orchestrator/ca_files.rs     # new: load/create <data_dir>/ca, 0600/0700 (M1)
├── src/orchestrator/enroll_http.rs  # new: HTTPS /v1/enroll listener (M2)
├── src/orchestrator/config.rs       # --enroll-listen, --public-url, --cert-lifetime (M2)
├── src/orchestrator/client.rs       # Owner-only token and revoke calls (M4)
├── src/orchestrator/authz.rs        # may_manage_enrollment (M4)
├── src/orchestrator/hub.rs, link.rs # connect check, RenewRequest, revoke disconnect (M3)
├── src/enroll.rs                    # new: `micold-daemon enroll` (key, CSR, pin) (M2)
└── src/orchestrator_link/renew.rs   # new: renewal scheduler with backoff (M3)
packages/protocol/src/api.ts                         # token + cert types (M4)
apps/client/src/components/CopyField.tsx             # new shared primitive (M4)
apps/client/src/features/settings/EnrollmentTokens.tsx  # new, in DaemonConnections section (M4)
apps/client/src/i18n/{en,pl}.json                    # strings (M4)
e2e/                                                 # mock Playwright + stack/kind enroll flow (M4)
docs/user-guide/{orchestrator-ca,remote-daemons,daemon-configuration}.md  # (M2, M3)
```

## Milestones

| ID | Deliverable | Covers | Done when |
|---|---|---|---|
| M1 CA and issuance core | `ca.rs`, `ca_files.rs`, migration NNNN (table rebuild/backfill for `token_id`) + fixture + migration-count tests, store extensions (both impls), research verdict already in R1 | FR-001..004, FR-002 lifetime, R2–R5, R10 | A CSR from P-256 key signs into a cert verifying against the CA with the URI SAN and serial; RSA/bad-signature CSRs refused distinctly; key file 0600; migration upgrades v0002 fixtures. |
| M2 Enrollment | `EnrollmentService::{create, list, revoke_token, enroll}`, HTTPS endpoint, daemon `enroll` subcommand and config keys, audit, CA docs start | FR-005..010, FR-003, FR-017 (enroll), FR-018, US1, SC-004, SC-005 (service/log scan) | 100 concurrent redeems → exactly 1; token never in reply-after-create, log or audit; daemon pinned to another CA refuses. |
| M3 Renewal, revocation, identity | `renew`, `check_connect` with challenge-signature proof (R12), `revoke_daemon`, `RevocationWatch` (broadcast + 2 s store poll), link frames + daemon scheduler, identity from cert, `orchestrator-ca.md` | FR-011..017, FR-023, US2–US4, US6, SC-002, SC-003, SC-006 | 10-min fake-clock cycle renews with no link drop; revoke closes local-socket link ≤ 5 s on a second replica sharing the store; expired cert cannot renew. |
| M4 Client API and web | Owner-only API, protocol types, `CopyField`, `EnrollmentTokens`, cert state in Daemons list, en/pl, mock Playwright, stack/kind e2e | FR-019..022, US5, SC-001, SC-007 | Non-Owner gets `forbidden` and no controls; token shown once; e2e daemon enrolls and appears ≤ 10 s. |

Each milestone is one PR on `main`. #1730 needs only M1–M3 (`check_connect`, `renew`,
`RevocationWatch`); #2142 M11 needs M4's create reply (`url`, `enroll_url`, `ca_sha256`, `token`,
`used_by_daemon`) and the dialog slot.

## Test strategy (requirement → layer)

| Requirement | Layer |
|---|---|
| FR-001, FR-002, R2 key rules, R4 SAN/serial | core unit (`ca.rs`), plus `FakeCa` swap test for FR-001 |
| FR-004, SC-005 | daemon integration: file modes; scan test over API replies, captured logs and audit rows for `mce_` and `PRIVATE KEY` |
| FR-005..009, SC-004 | core unit over `MemoryAuthStore`; daemon integration over SQLite and Postgres (100-task race) |
| FR-010, FR-017, SC-006 | daemon integration: real rustls on loopback, daemon client with right and wrong CA |
| FR-011, FR-012, SC-002 | core unit with fake clock (10-min `unchecked_for_tests`); daemon integration over local-socket link |
| FR-016 key possession (R12) | core unit: valid cert with wrong-key signature, replayed nonce, expired nonce → refused; daemon integration on the local socket |
| FR-013..016, SC-003 | core unit; daemon integration with two orchestrator instances on one SQLite file |
| FR-018 | daemon config parsing tests (`config_wiring`) |
| FR-019..022, SC-007 | daemon client-API tests (Owner/Operator/Viewer); vitest; mock Playwright ×3 engines; stack/kind e2e |
| FR-023 | docs CI; quickstart §C backup/restore walk-through |

## Compatibility

- **#1730**: consumes `check_connect`, `renew` and `RevocationWatch` unchanged; may serve its TLS
  WebSocket on the enrollment listener (R6). The identity rule (FR-016) is enforced in
  `check_connect`'s return value, not in the link code.
- **#2126 / #2142 M11**: migration numbered by the R10 rule; `used_by_daemon`, `url`, `enroll_url`, `ca_sha256`
  and the 5 min..24 h token lifetime match `specs/2126-orchestrator-github-tokens/plan.md` D15;
  `CopyField` and the create dialog's slot are reused by its pairing UI; `micold-daemon pair`
  calls the same enrollment client as `micold-daemon enroll`.

## Open items owned elsewhere

- `/pair` and `/install.sh` are served on the public listener behind `--public-url` with the
  operator's public certificate, not on the private-CA enrollment listener (research R13). Owner:
  #2142 (#2126 M11).

## Complexity Tracking

None.
