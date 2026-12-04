# Autopilot ledger — #1729 enrollment-ca

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1729 "feat: built-in CA, enrollment tokens and CSR, short-lived certs, renewal, revocation" plus the web-part comment (Daemons settings token UI, en+pl, mock Playwright and stack/kind e2e); compatible with #1730 and #2142 (M11 pairing). labels: flow:feature, effort:high, in-progress
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1729
- **Worktree branch**: claude/project-thread-3g0bgq
- **Started**: 2026-12-04
- **Phase**: implement (M1)
- **Next step**: orchestrator diff review of M1 (head in the unit's return), open the M1 PR, merge, then M2

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2145 | design | merged | 797fdc24e |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T019 | full | CA core + token enrollment over HTTPS endpoint and `micold-daemon enroll` | | implemented, gate green, awaiting diff review |
| M2 | T020–T032 | full | Renewal, revocation disconnect, identity from cert, CA doc | | pending |
| M3 | T033–T039 | full | Owner client API and web token UI, e2e | | pending |
| close | T040 | docs | Quickstart walk-through, no code: done in the close PR | | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Build or buy the CA | Plan step evaluates step-ca, Teleport, headscale, NetBird, Nebula; spec fixes interface behaviour only | agent-resolved | spec.md#Clarifications |
| D2 | spec | Where enrollment runs | One server-TLS request outside the link (no cert yet); renewal over the link | agent-resolved | spec.md#Clarifications |
| D4 | plan | Buy or build the CA | Build on rcgen behind CertificateAuthority; step-ca/Teleport/headscale/NetBird/Nebula rejected as default (extra service or non-X.509, Principle IV); step-ca adapter possible later | agent-resolved | research.md#R1 |
| D5 | plan | Short cert lifetimes in tests | CertLifetime::unchecked_for_tests under feature test-support (dev-dependency only); config keeps 1h-7d | agent-resolved | research.md#R5 |
| D3 | spec | Token lifetime | Default 1 h, range 5 min to 24 h (covers #2142's 30 min) | agent-resolved | spec.md#Clarifications |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | spec.md | 35f343d129dec4f7a292fdc5f6df37931876132f | f91aaaaadd10a21dd3111a5e2e7a5d89ef9ec9f8:35f343d129dec4f7a292fdc5f6df37931876132f | CHANGES: 2 MAJOR, 3 MINOR (opus, via coordinator); all fixed in spec.md |
| Review spec | 2 | spec.md |  |  | CLEAN |
| Review plan | 1 | plan.md, research.md, data-model.md, contracts/ |  |  | CHANGES: 3 MAJOR, 2 MINOR (opus, via coordinator); all fixed: F1 R10 numbering rule, F2 R12 challenge proof, F3 R13 /pair on public listener (open item #2142), F4 url vs enroll_url, F5 token_id backfill |
| Review plan | 2 | plan artifacts |  |  | CHANGES: F4 remained (command/config_line used url); fixed to enroll_url; no round 3 per coordinator |
| Review tasks | 1 | tasks.md |  |  | CHANGES (opus, via coordinator): F1–F4 MAJOR, F5–F7 MINOR; all fixed. Also aligned cert profile (optional tenant SAN), daemon files and revocation-source trait to #1730 |
| Review tasks | 2 | tasks fix diff |  |  | F1–F7 fixed (sonnet); last nits fixed: sign() tenant arg, T037 order, T023/T027 paths, RevocationSource named; no round 3 per coordinator |
| Clarify | 1 | spec.md |  |  | CLEAN: no NEEDS CLARIFICATION markers |
| tasks | 3 | 2145 | 85927c62d7f6fc01031beec3c9061c5d3bca57b0 | tasks.md | CLEAN (sonnet re-review) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. M1 (T001-T019) is implemented and ticked. Notes for the reviewer and for M2/M3:

- Migration is `0003_enrollment_ca.sql` (main had 0001, 0002); fixture `v0003.sql` added, the shipped `v0002.sql` is untouched. The backfill case seeds two pending enrollments at version 2 in `store_migrations.rs` (a fixture is never edited once shipped).
- `AuthStore::redeem_enrollment` is replaced by `redeem_enrollment_issuing` (token spend, `enrolled_daemons` row and `cert_serials` row in one transaction); existing store tests were moved to it. `revoke_daemon`, `revoked_since`, `record_renewal` are implemented in both stores and tested (M2 uses them).
- `[orchestrator]` already had `enrollment_token_file`; FR-018's "token_file" is that key. Added `ca_sha256` (rule O6) and `enroll_url` to the config. Config parsing is tested in `micold-core` `daemon_config/tests.rs` (not `config_wiring.rs`, which is a process test).
- `micold-daemon enroll` writes `daemon.key`, `daemon.crt`, `ca.crt` into `<data_dir>/enrollment/` (`--out-dir`, `--key-file`, `--cert-file`, `--ca-out`) and prints the `[orchestrator]` table to stdout; it does not edit `daemon.toml`.
- Server cert for the enrollment listener is refreshed by a 10-minute task (reissue in the last third); only `ca_files` tests cover the reissue rule, the swap in `ServerCert::replace` is not exercised by a timer test.
- Postgres cases ran against a local PostgreSQL 16 (`MICOLD_TEST_POSTGRES_URL`); `cargo-nextest` is not installed here, so the gate ran `cargo test`.

## Open escalation

None.

## Follow-ups not done

None.
