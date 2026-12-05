# Tasks: Daemon link over TLS WebSocket, with reconnect and resumable streams

**Input**: `specs/1730-tls-websocket-resumable-link/` — spec.md, plan.md, research.md, data-model.md,
contracts/link-carrier.md, contracts/resume.md, quickstart.md
**Tests**: mandatory (Constitution I). Each test task precedes the code it covers and must fail first.

Format: `- [ ] T### [P?] [Story?] description with file path`. `[P]` = different files, no dependency
on an unfinished task.

## Phase 1: Setup

- [x] T001 Add workspace deps `tokio-rustls`, `tokio-tungstenite` (rustls feature, ring), `x509-parser`, and dev-dep `rcgen` in `Cargo.toml`; wire them into `crates/micold-core/Cargo.toml` (x509-parser; rcgen dev) and `crates/micold-daemon/Cargo.toml` (research R1-R3)

## Phase 2: Foundational (wire 98, resume rules)

- [x] T002 [P] Unit tests for `Backlog` (dense seq per direction, `LinkAck` trim, bounded eviction counting frames and bytes by seq range, `replay_from`, `Gap` when `oldest_seq > last_seq + 1`) and `Receiver` (duplicate drop, last received seq) in `crates/micold-core/src/orchestrator/resume.rs` `#[cfg(test)]`
- [x] T003 Implement `Backlog`, `Receiver`, `ConnPosition`, `ConnResume`, `Gap`, `RESUME_WINDOW` (15 min), injectable bound, per data-model.md, in `crates/micold-core/src/orchestrator/resume.rs`; export from `orchestrator/mod.rs`
- [x] T004 [P] Round-trip/serde tests for `LinkResume`, `LinkAck` (both directions), `StreamGap` control, preamble `streams` in `LinkAnnouncement`, and `/api/ws` `stream_gap` body, in `crates/micold-core/src/protocol/messages.rs`, `orchestrator/announce.rs`, `client_api/messages.rs` test modules
- [x] T005 Add those messages and fields (contracts/resume.md) in `crates/micold-core/src/protocol/messages.rs`, `crates/micold-core/src/orchestrator/announce.rs`, `crates/micold-core/src/client_api/messages.rs`; document dense per-direction `seq` in `crates/micold-core/src/protocol/routing.rs`
- [x] T006 Bump `PROTOCOL_VERSION` 97 -> 98 with changelog line and update the schema hash test in `crates/micold-core/src/protocol/version.rs`; first add a test that a v97 peer gets `VersionMismatch` (or cite the existing one) (FR-012)

## Phase 3: User Story 3 on the Unix carrier — a drop loses and duplicates nothing (P1) 🎯 MVP

**Goal**: routed conns survive a carrier loss on #1725's Unix carrier; replay only what follows; explicit gap.
**Independent test**: `tests/orchestrator_resume/` with a Unix cut-proxy.

- [x] T007 [US3] Cut-proxy helper (stalls without close, resumes on command) and harness in `crates/micold-daemon/tests/orchestrator_resume/main.rs` + `support.rs`
- [x] T008 [US3] Integration test: subscribed client, 60 s-equivalent cut while a session emits at ≥50 lines/s and ≥10 events/s, every frame once and in order (US3.1) in `tests/orchestrator_resume/main.rs`
- [x] T009 [US3] Integration tests: overflow with a tiny injected bound yields exactly one `StreamGap` with counts then live output (US3.2); stream that ended during the drop delivers its tail then end (US3.3); subscribe/unsubscribe while down; orchestrator restart closes the parked conns (Decision 4: no conn survives it to carry a gap `None`); two clients each resume (Edge Cases) in `tests/orchestrator_resume/main.rs`
- [x] T010 [US3] Daemon outbound `Backlog` and inbound `Receiver` per conn; send `LinkAck` on receive in `crates/micold-daemon/src/orchestrator_link/virtual_conn.rs`
- [x] T011 [US3] `steady` returns `ParkedConns` instead of dropping conns; `attempt` puts positions in the preamble; handle `LinkResume`, replay, emit `StreamGap`; expire at `RESUME_WINDOW` in `crates/micold-daemon/src/orchestrator_link/dial.rs` and `orchestrator_link/mod.rs`
- [x] T012 [US3] Orchestrator `Hub` parks routes per daemon id (queues, client keys, receivers/backlogs) with a `RESUME_WINDOW` timer calling today's ending code; relink of a parked id is not `AlreadyLinked` in `crates/micold-daemon/src/orchestrator/hub.rs`
- [x] T013 [US3] Orchestrator link answers preamble `streams` with `LinkResume`, sends/consumes `LinkAck`, replays inbound backlog in `crates/micold-daemon/src/orchestrator/link.rs`
- [x] T014 [US3] Forward `StreamGap` to socket clients as routed control and to `/api/ws` clients as `stream_gap` in `crates/micold-daemon/src/orchestrator/terminal.rs` and `orchestrator/ws.rs`
- [x] T015 [US3] User guide: resume window and gap notice in `docs/user-guide/orchestrator-mode.md`; protocol 98 and resume in `docs/daemon.md`

## Phase 4: User Stories 1, 2, 4 — TLS WebSocket carrier with mTLS (P1)

**Goal**: a daemon dials `[orchestrator] url` over mTLS WebSocket; bad certificates are refused; backoff unchanged.
**Independent test**: `tests/orchestrator_tls/` with an rcgen CA.

- [x] T016 [P] [US1] Unit tests for `identity_of(der)` (SAN URI daemon id and tenant, serial, missing/duplicate URI) with rcgen DER in `crates/micold-core/src/orchestrator/cert_identity.rs`
- [x] T017 [US1] Implement `cert_identity::identity_of` per contracts/link-carrier.md in `crates/micold-core/src/orchestrator/cert_identity.rs`; export from `orchestrator/mod.rs`
- [x] T018 [P] [US2] `RevocationSource` trait and `NoRevocations` (serial = lowercase hex, research R7) with a unit test in `crates/micold-core/src/orchestrator/revocation.rs`; export from `orchestrator/mod.rs`
- [x] T019 [P] [US2] Tests then `RefuseReason` variants (no cert, wrong CA, expired, revoked, id mismatch, tenant mismatch) and messages in `crates/micold-core/src/orchestrator/announce.rs`; tests then `LinkStatus::TlsFailed(TlsFailure)` and its report (carrier, reason) in `crates/micold-core/src/orchestrator/dial.rs` and `crates/micold-core/src/ssh/status.rs` (FR-011)
- [x] T020 [P] [US1] Tests then rule L2 (both `[orchestrator]` and enabled `[orchestrator_link]` rejected, naming both) in `crates/micold-core/src/daemon_config/validate.rs`, plus a `config check` integration test (FR-013)
- [x] T021 [P] [US1] Unit test then `WsStream<S>` `AsyncRead + AsyncWrite` over `WebSocketStream` (binary frames, close, partial reads) over `tokio::io::duplex` in `crates/micold-daemon/src/carrier/ws_stream.rs` (FR-005)
- [x] T022 [US1] Test harness: rcgen CA, server and client certs (valid, expired, other CA, wrong id), orchestrator with `[link_listener]` and real dialer in `crates/micold-daemon/tests/orchestrator_tls/main.rs` + `support.rs`
- [x] T023 [US1] Integration tests: link over mTLS and route a session (US1.1); announced id differs from certificate refused (US1.2); server cert failures (unknown CA, expired, wrong hostname) each show `TlsFailed` with that reason in `remote status` (US1.3, FR-011) in `tests/orchestrator_tls/main.rs`
- [x] T024 [US2] Integration tests, one per SC-004 case: no cert, wrong CA, expired, revoked serial (test `RevocationSource`), mismatched id, mismatched tenant; no link byte before refusal; a revoked refusal shows reason `revoked` in the daemon's `remote status` (US2.1, US2.2) in `tests/orchestrator_tls/main.rs`
- [x] T025 [US4] Integration tests: unreachable orchestrator backs off per `RetryPolicy` with sessions untouched (US4.1); relink after return (US4.2); certs replaced between dials and between accepts are picked up (FR-010) in `tests/orchestrator_tls/main.rs`
- [x] T026 [US1] Tests then `[link_listener]` config and `--link-listen` flag (parse, flag overrides config, absent = off) in `crates/micold-daemon/src/orchestrator/config.rs` (off by default, FR-001)
- [x] T027 [US1] Listener: TCP accept, stat-and-rebuild cached `ServerConfig` with mandatory `WebPkiClientVerifier`, `/link` upgrade, `WsStream` into `link::serve_connection` with `Carrier::Tls { identity }` in `crates/micold-daemon/src/orchestrator/link_listener.rs` (FR-001, FR-002, FR-010)
- [x] T028 [US2] Identity and revocation checks before `Registry::claim`, `RevocationSource` in `Shared` (default `NoRevocations`), refusal logged with id and serial in `crates/micold-daemon/src/orchestrator/link.rs` (FR-003, FR-009)
- [x] T029 [US1] `ClientConfig` from files per dial, `dial_tls_ws(url)`, `classify_tls` with unit tests in `crates/micold-daemon/src/orchestrator_link/tls.rs` (FR-004, FR-010, FR-011)
- [x] T030 [US4] Carrier choice in `spawn_for` (TLS / Unix / none / "awaiting enrollment"); TLS failures use `after_refusal` in `crates/micold-daemon/src/orchestrator_link/mod.rs` (FR-006)
- [x] T031 [US1] User guide: `[orchestrator]` dials and rule L2 in `docs/user-guide/daemon-configuration.md`; `[link_listener]`/`--link-listen` in `docs/user-guide/orchestrator-mode.md`; carrier, certificate profile (research R3) and status reasons in `docs/daemon.md`

## Phase 5: Polish — both-carrier proof

- [x] T032 [US3] Resume tests on the TLS carrier with a TCP cut-proxy (reuse T007 helper, parameterised by carrier) in `crates/micold-daemon/tests/orchestrator_resume/main.rs`
- [x] T033 [US1] SC-001: link on a non-loopback address, skipped with a reason if none, in `tests/orchestrator_tls/main.rs`
- [x] T034 [US4] SC-003: 5-minute outage on the TLS and Unix carriers (parameterised like T032), paused/injected clock, dial attempts counted against the capped delay, every session still running, link restored, `#[ignore]` in `tests/orchestrator_resume/main.rs`
- [x] T035 [US3] SC-002 soak: 20 x 60 s cut per carrier with the emitter at ≥50 lines/s (with 10 structured events/s from `Rig::events`, added in the close-out), `#[ignore]`; record results in `specs/1730-tls-websocket-resumable-link/quickstart.md`
- [x] T036 SC-005: confirm existing suites pass with no listener and no `[orchestrator]` table; quickstart "By hand" was not run (needs a second machine and iptables); steps 1-4 are covered by orchestrator_tls, step 5 by the soak; see quickstart.md Results; run `scripts/gate.sh`

## Dependencies

Setup -> Foundational -> US3 (Unix) -> US1/US2/US4 (TLS) -> Polish. Within a phase, tests before code.
T016, T018-T021 are parallel. T032 and T034 need T007 and T027-T030.

## Implementation Strategy

MVP is M1: resume on the existing Unix carrier, independent of #1729. M2 adds the TLS carrier with only
rcgen certificates. M3 proves resume on both carriers and the success criteria.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Resumable routed conns on the Unix carrier 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: on the Unix link carrier, a carrier cut leaves a subscribed client's stream complete and in order, or with one explicit `StreamGap`; wire protocol is 98.
- **Satisfies**: US3 acceptance scenarios 1–3 (Unix), US4 scenario 2 (Unix); FR-007, FR-008, FR-012
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_resume`; `mise run test-core` (resume)
- **Depends on**: —
- **Tier**: full

### M2 — TLS WebSocket carrier with mTLS

- **Tasks**: T016–T031
- **Deliverable**: a daemon with `[orchestrator]` and a certificate links to an orchestrator's `[link_listener]` over mTLS WebSocket; each bad-certificate case is refused with a named reason and `remote status` shows TLS failures.
- **Satisfies**: US1 1–3, US2 1–2, US4 1–2; FR-001–FR-006, FR-009–FR-011, FR-013; SC-004
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_tls`
- **Depends on**: M1
- **Tier**: full

### M3 — Both-carrier proof

- **Tasks**: T032–T036
- **Deliverable**: the resume suite passes on the TLS carrier too, the non-loopback and 5-minute outage tests exist, and the soak results are recorded.
- **Satisfies**: SC-001, SC-002, SC-003, SC-005
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_resume --test orchestrator_tls -- --include-ignored`; `scripts/gate.sh` (T036); quickstart.md results
- **Depends on**: M2
- **Tier**: full

## Phase 6: TDD remediation

Source: `tdd/verification.md` (verdict FAIL, 72ac7ec32). T037-T041 are done in the close-out; T042-T044 are test-strength follow-ups, recorded in the ledger.

- [x] T037 Finding 2 (HIGH): add a test that a parked route ends at `RESUME_WINDOW` and that a relink before it resumes (paused clock), for `Hub::expire` in `crates/micold-daemon/src/orchestrator/hub.rs:195` and the daemon-side `parked_since` clear in `crates/micold-daemon/src/orchestrator_link/mod.rs:373`; prove it fails with `Hub::expire` made a no-op: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_resume a_parked_route`
  Done as `a_parked_route_ends_when_the_resume_window_is_over` in `orchestrator_resume` (both carriers, paused clock after the cut); it fails with `Hub::expire` a no-op. A relink inside the window is `a_cut_loses_and_repeats_nothing` and the soak. The daemon-side `parked_since` clear stays unpinned (T045 candidate, not built).
- [x] T038 Finding 3 (HIGH, uncommitted): restore `RUNS` to 20 in `crates/micold-daemon/tests/orchestrator_resume/main.rs:296` before the events work is committed; `grep -n "const RUNS" crates/micold-daemon/tests/orchestrator_resume/main.rs` shows 20
- [x] T039 Finding 4: commit the structured-event source and the events assertions for SC-002 (`Rig::events`, `Output::events`), then re-run the soak and update `quickstart.md` Results: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_resume -- --ignored twenty_60`
- [x] T040 Finding 5: pin the `TlsFailure` reason in `sc004_a_client_certificate_of_another_ca_is_refused` and `sc004_an_expired_client_certificate_is_refused` (`crates/micold-daemon/tests/orchestrator_tls/main.rs:243,254`): `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_tls sc004`
- [x] T041 Finding 6: reword SC-005 in `spec.md` to say existing suites pass with only the listed FR-008 edits, or restore the old assertions; name the changed tests
- [ ] T042 Finding 8: add an integration check that the daemon sends no frame at or below the orchestrator's last seq on resume (counted on the wire, not after receiver dedup) in `crates/micold-daemon/tests/orchestrator_resume/main.rs`
- [ ] T043 Finding 7: replace the 4 s sleep in `orchestrator_tls/main.rs:325` with a count of dial attempts against the `RetryPolicy` delay
- [ ] T044 Finding 12: run `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_terminal` under load three times and record whether `an_evicted_position_starts_with_a_gap` is flaky

