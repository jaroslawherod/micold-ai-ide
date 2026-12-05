# Autopilot ledger — #1730 tls-websocket-resumable-link

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 1730 — issue #1730 "feat: daemon link over TLS WebSocket — reconnect, resumable streams"; labels: effort:high, flow:feature (in-progress added)
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1730
- **Worktree branch**: claude/project-thread-mv9nf8
- **Started**: 2026-12-04
- **Phase**: close
- **Next step**: dispatch the close unit (fresh thread, `/speckit-autopilot resume`). M3 merged as #2167 (37c0fc6f). jaro approved merging #1730 PRs on green.
- **Environment note**: fell back from no-mise cloud (preflight failed: no mise, gh porcelain refused); proceed under cloud overrides: scripts/gate.sh instead of mise, only `gh api` REST works, merge main in never rebase/force-push, wipe target/ if disk is short.
- **Merge of main (#1729 M2)**: kept #1729's RevocationSource/NoRevocations/RevocationWatch and RefuseReason::{Revoked,BadCertificate}; #1730's cert-identity reasons stay beside them. Shared::revocations() now falls back to the EnrollmentService (#1729's revocation store) when no link listener sets a source. Both carriers present the enrolled LinkCert and renew over the link; over TLS an orchestrator without enrollment may accept unchallenged (`dial::attempt_on`, the TLS handshake already proved the cert). orchestrator_tls 13/13, orchestrator* suites, fmt and clippy green.
- **Coordination**: #1729 (CA, enrollment) is built in a parallel thread; no 1729 spec on origin/main or any remote branch at 2026-12-04. This spec consumes only files (`[orchestrator]` of #1728, listener cert/key/client-CA) and a revocation trait; align names when 1729's spec lands. Aim for 3-4 milestones.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2146 | design | merged | 4b91e3ae |
| #2158 | M1 | merged | e5d705f52 |
| #2162 | M2 | merged | e5537478 |
| #2167 | M3 | merged | 37c0fc6f |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | resume on Unix carrier, wire 98 | #2158 | merged |
| M2 | T016–T031 | full | TLS WebSocket carrier with mTLS | #2162 | merged e5537478 |
| M3 | T032–T036 | full | both-carrier proof, SC-001..003, SC-005 | #2167 | merged 37c0fc6f |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| 4 | M1 implement | FR-008 "unknown" gap after an orchestrator restart? | Not emitted on resume: a restarted orchestrator holds no conn, so the daemon closes its parked conns (contracts/resume.md "Orchestrator restart") and clients reconnect with the #2061 `TerminalLogCursor` (replay or `TerminalLogReset`/`TerminalLogGap`); `Gap { None, None }` stays in core for a carrier that can name the stream | agent | contracts/resume.md "Orchestrator restart"; no conn survives to carry a notice |
| 3 | tasks | RevocationSource serial format? | lowercase hex string; #1729 EnrollmentService implements it (research R7) | coordinator | agreed with #1729 |
| 2 | plan | Milestones? | M1 resume on Unix carrier, M2 TLS WS carrier, M3 both-carrier proof + docs | agent | plan.md Milestones |
| 1 | clarify | Both `[orchestrator]` and `[orchestrator_link]` set? | config check rejects (FR-013) | PROVISIONAL, pending user | 1725 spec Clarifications; 1724 AlreadyLinked |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review spec | 1 | spec.md | 35f343d129dec4f7a292fdc5f6df37931876132f | e7e58eab18aa62d59f56d0684d371009b5e17d63:35f343d129dec4f7a292fdc5f6df37931876132f | CHANGES: 3 MAJOR, 3 MINOR; all fixed (F1-F6) |
| Review spec | 2 | spec.md | a3f3c72c8871388e8555e9046a9e07ca9b4f99de | b52a3897e571bf6f0e7d09d7148be0e0f57bdf56:2513eb093fb9961a9fe3c78309a04262c9fe066f | CLEAN: minor only, fixed |
| Review plan | 1 | plan, research, data-model, contracts, quickstart | 1952f4d5884b71646d23639ec08c129bf7d2bb97 | dd97d22bae18ec02022caf6cf3927899f25689ce:1952f4d5884b71646d23639ec08c129bf7d2bb97 | CLEAN: minor only, fixed |
| Review tasks | 1 | tasks.md | b985a0741f0e774692700e8de2be542d77a34083 | 35f343d129dec4f7a292fdc5f6df37931876132f:b985a0741f0e774692700e8de2be542d77a34083 | CHANGES: 4 MAJOR, 3 MINOR; all fixed (F1-F7) |
| Review tasks | 2 | tasks.md | 5fa56489cbd3d6c7bbfe4448cbf28932a3585a13 | 35f343d129dec4f7a292fdc5f6df37931876132f:fc0fbf659f66709cb62a37da2629b485039b3b25 | CLEAN: one minor, fixed |
| Review A M1 | 1 | origin/main...HEAD (code-review high) | 2258c47e136e9cdd2f93deb9ebf239214415e19c | c7b8d5d080580f3bde94888bb99560355a0d0361:2258c47e136e9cdd2f93deb9ebf239214415e19c | CHANGES: 7 important, 2 nit; 6 important + 1 nit fixed, F7 answered by Decision 4, F9 declined |
| Review A M1 | 2 | 2258c47e1..e83d6b296 (code-review high, fix diff) | e83d6b296 | — | CHANGES: 4 important, 2 nit; all fixed (End resent on every attach and source drained; non-offline refusal ends a held route via the hub; silent link unhooked while parked; register_link a plain insert; stale position counted from the ack); plus a `waiting` counter race found while re-running the suite |
| Review A M1 | 3 | e83d6b296..7f10ccbef (code-review high, fix diff) | 7f10ccbef | — | CHANGES: 4 important, 1 nit; all fixed in 7f2461c74 (silent-link unhook reverted; routes opened after a loss restart on relink; refused req answered `unknown`, conn marked ended). Round limit reached: fixes unreviewed, escalated |
| Review A M1 | 4 | 7f10ccbef..cee793cc1 | — | — | round 4 (orchestrator re-review of 7f10ccbef..cee793cc1): pass, 2 minor fixed |
| Review A M2 | 1 | origin/main...995ae0ffa (code-review high) | 995ae0ffa | — | CHANGES: 4 important, 4 nit; fixed: SEC1/combined PEM keys by label, non-TLS upgrade errors are unreachable, tenant compared normalized, L3 `listen` optional, lock not held across rebuild, L2 log only when TLS chosen, fmt; enroll `url` vs link port documented (follow-up) |
| Review A M3 | 1 | origin/main...aad80c0f3 (code-review high) | aad80c0f3 | — | CHANGES: 1 important, 7 nit; fixed: soak reader bounded, TLS rig binds `127.0.0.1:0`, one carrier macro, daemon.md, restart test noted Unix-only, tasks ticked, results recorded; 2 declined |
| Review close | 1 | working-tree diff (code-review high, forked skill: no Agent tool in this thread) | — | — | 2 important, 6 nit: all fixed (soak events not yet recorded in quickstart -> re-run, 40/40 green and recorded; parked-route test lower bound added; doc pointers, counts and stale audit text corrected); DecryptError substring pin kept (observed alert, commented) |
| Review B M3 | 1 | conformance (sonnet) | 4de2297cf | 8e764522c003b38ef38b5ad23a95c1968980ec64:4de2297cf9a1fbcc40b7eb6a2c18760baec99ca2 | CHANGES: 2 MAJOR, 2 MINOR; F1-F3 fixed (drift-M3.md, T036 text, SC-002 note), F4 noted: this feature ran without the tdd skills (no tdd/ dir) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | A | F9 unused deps `tokio-rustls`, `x509-parser`, `rcgen` | Moot after merging main: #1729 (merged) added the same workspace deps; M1 now adds none (T001 satisfied by #1729) |
| M1 | A | F7 T009 "gap None" not implemented | Decision 4: no conn survives an orchestrator restart to carry it; T009 text amended |

| M3 | A | dial-rate bound `180/15+1` looks loose given the stall per dial | The spec's SC-003 bound is one dial per capped delay; a tighter bound would encode the stall time, which is the dialer's own timeout, not the contract |
| M3 | A | SC-001 test passes silently without a non-loopback address | Task T033 and the spec say "skipped with a reason if none"; it prints the reason |

## Handover

All milestones (M1-M3) merged. Next: the close unit (close, review, review-rounds, gate, pr) from branch claude/project-thread-ysxci2. Close must decide the SC-002 "10 structured events/s" gap (Follow-ups) and run speckit-tdd-verify (no tdd/ dir: this feature ran without the tdd skills).

## Open escalation

None.

Note: M1 (15 tasks) and M2 (16 tasks) exceed ~10; kept whole: M1 is foundational+US3 with one deliverable, M2's stories share one carrier that cannot ship half-built.

## Follow-ups not done

- M2: the TLS test rig module is `tests/orchestrator_tls/tls_support.rs` (`support` is the shared `../orchestrator/support.rs`); the revocation source rides `Shared` via `LinkListener::with_revocations` (default `NoRevocations`); #1729's store is not wired to it yet.
- M2: another CA with the same subject name fails as `BadSignature`, classified `UnknownCa` (contract table amended).
- M2 review A F1: `micold-daemon enroll` prints the enrollment endpoint's origin as `[orchestrator] url`; the link listener may be on another port, so the user edits the port (documented in orchestrator-mode.md). Proper fix: the enrollment reply names the link URL (#1729 follow-up).
- M2: `[link_listener]` lives in the orchestrator's `--config` file (core `DaemonConfig`), rule L3 checks its keys.

- M1 T001: `tokio-tungstenite` keeps `handshake` only; the `rustls` feature is not needed for the R2 byte-pipe adapter over `tokio-rustls` — M2 adds it if the dialer uses tungstenite's TLS.
- M1 T007: the rig lives in `tests/orchestrator_resume/rig.rs` (`support` is the shared `../orchestrator/support.rs`).
- M1 T008: the stream under test is a PTY session's terminal output at 50 lines/s; structured events ride the same conn and are not exercised separately.
- M1 T009: orchestrator restart closes the daemon's parked conns (contracts/resume.md "Orchestrator restart"); a `StreamGap { None, None }` for a resubscribe without position is not emitted (no such path exists for socket clients: they reconnect and use `TerminalLogCursor`).
- M1: the orchestrator acknowledges each second (its check tick), not also every 256 frames; the daemon does both.
- M1: the web client (`RealOrchestratorApi.ts`) ignores `stream_gap` (falls to `default`); showing it in the terminal view is follow-up work.
- M1 gate (cloud, cee793cc1): fmt, clippy and the workspace suite green (7430 passed, after installing `openssh-client` for the signing tests); `scripts/tests` red only on 7 `facts:` cases of the autopilot suite, which this diff does not touch (outside this flow).
- M2 gate (cloud): fmt and clippy green via scripts/gate.sh; nextest not installable (download refused), so `cargo test --workspace`: 7483 passed, 8 failed, all environment-only (root-run permission tests the gate runs unprivileged, and the signing test needing `ssh-keygen`), plus one M2 test assertion fixed after.
- M3 T035: the soak's session emits terminal output only (50 lines/s); the 10 events/s half of SC-002 is not built (no event source in the rig; requests sent while the link is down are not events and overrun the 64-frame live queue by design). Recorded in quickstart.md Results.
- M3 T036: "By hand" needs a second machine and iptables; not run. M3 gate (cloud): fmt and clippy green; `cargo test --workspace` 7546 passed, 7 environment-only failures (root-run permission tests, ssh-keygen); `scripts/tests` red only on `container-runtime` and `local-stack-kind` (no container runtime). nextest not installable.
- M3: `an_orchestrator_restart_closes_the_parked_conns` stays Unix-only (the restart helper rebinds a local socket).
- Close: SC-002's 10 events/s is now proven: `Rig::events` broadcasts `SessionTitleChanged` 10/s; soak 20 x 60 s per carrier green with it (2358 s) and a short non-ignored test. `speckit-tdd-verify` verdict FAIL stands on finding 1 (no test-first evidence: feature ran without the tdd skills, no tdd/ cycle log); test-strength fixes done for findings 2-6 (see `tdd/verification.md` Close-out resolution).
- Close, open test-strength follow-ups (tdd findings 7-12): T042 no integration check that the daemon sends nothing at or below the orchestrator's last seq on resume; T043 TLS US4.1 backoff asserted with a 4 s sleep; T044 `ws_terminal::an_evicted_position_starts_with_a_gap` possibly load-sensitive; the daemon-side `parked_since` clear in `orchestrator_link/mod.rs` has no test; gap count not pinned against missing lines (finding 9).
