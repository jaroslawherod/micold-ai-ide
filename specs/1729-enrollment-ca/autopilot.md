# Autopilot ledger — #1729 enrollment-ca

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1729 "feat: built-in CA, enrollment tokens and CSR, short-lived certs, renewal, revocation" plus the web-part comment (Daemons settings token UI, en+pl, mock Playwright and stack/kind e2e); compatible with #1730 and #2142 (M11 pairing). labels: flow:feature, effort:high, in-progress
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1729
- **Worktree branch**: claude/project-thread-ohkv6k
- **Started**: 2026-12-04
- **Phase**: done
- **Next step**: handoff
- **Gate (M3)**: fmt, clippy core+workspace, `cargo test --workspace --no-fail-fast` (nextest stand-in), api-types check, client lint/typecheck/jest (1001) and the mock Playwright suite (65, Chromium) and the stack enrollment e2e (Chromium) all green; red only for the environment: `session_extras` needs `ssh-keygen`, `scripts/tests/container-runtime.test.sh` and `local-stack-kind.test.sh` fail the same on origin/main here (no `rm` on their PATH, no docker). After the review fixes (96f0e52) the re-run was red only for `session_extras` plus the `orchestrator_route` `link_drop` load flake (passes alone and in its full binary); the fix diff touches no client, API-type or script file. The six root-only tests were skipped by the gate and are left to CI. Firefox and WebKit specs run only in CI.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2209 | close | open | |
| #2186 | M3 | merged | b9fd89a09 |
| #2159 | M2 | merged | eed9787a7 |
| #2153 | M1 | merged | 04b7c66cc |
| #2145 | design | merged | 797fdc24e |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T019 | full | CA core + token enrollment over HTTPS endpoint and `micold-daemon enroll` | #2153 | merged 04b7c66 |
| M2 | T020–T032 | full | Renewal, revocation disconnect, identity from cert, CA doc | #2159 | merged eed9787a7 |
| M3 | T033–T039 | full | Owner client API and web token UI, e2e | #2186 | merged b9fd89a09 |
| close | T040 | docs | Quickstart walk-through, no code: done in the close PR | #2209 | open |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Build or buy the CA | Plan step evaluates step-ca, Teleport, headscale, NetBird, Nebula; spec fixes interface behaviour only | agent-resolved | spec.md#Clarifications |
| D2 | spec | Where enrollment runs | One server-TLS request outside the link (no cert yet); renewal over the link | agent-resolved | spec.md#Clarifications |
| D4 | plan | Buy or build the CA | Build on rcgen behind CertificateAuthority; step-ca/Teleport/headscale/NetBird/Nebula rejected as default (extra service or non-X.509, Principle IV); step-ca adapter possible later | agent-resolved | research.md#R1 |
| D5 | plan | Short cert lifetimes in tests | CertLifetime::unchecked_for_tests under feature test-support (dev-dependency only); config keeps 1h-7d | agent-resolved | research.md#R5 |
| D3 | spec | Token lifetime | Default 1 h, range 5 min to 24 h (covers #2142's 30 min) | agent-resolved | spec.md#Clarifications |
| D6 | M3 | Who may list tokens | Every enrollment request is Owner only, the list included (`Access::SettingsWrite`, `authz::may_manage_enrollment`); a non-Owner's list is `forbidden`, which is how the client knows to show no token control (no role is sent to it) | agent-resolved | contracts/client-api.md |
| D7 | M3 | Wire names and `config_line` | `create_enrollment_token`, `list_enrollment_tokens`, `revoke_enrollment_token`, `revoke_daemon {daemon_id, reason}`; `config_line` is the `[orchestrator]` table (`url`, `enroll_url`, `ca_sha256`, `enrollment_token_file`) since `enroll_url` is a real key; tasks.md T034 named `client.rs`, the API lives in `enroll_api.rs`/`ws.rs`/`directory.rs` | agent-resolved | contracts/client-api.md |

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
| Review A M2 | 1 | origin/main...HEAD | dfd37c3e3 |  | CHANGES: 6 important, 4 nit (code-review high, forked). Fixed: revoke race before register_link (re-check after registration), renew resend vs slow reply (wait 2x liveness deadline), two-file swap (.next then rename), version-incompatible peers never challenged, link closes at cert expiry (revoke always has a serial), log wording, idempotent revoke + publish before audit, shared hex/certificate_der helpers, renewal before halfway refused (not_due). Declined 2 (see below) |
| Review M2 | 2 | origin/main...HEAD |  |  | CHANGES: 2 MINOR fixed (a refusal before any challenge is `Handshake::Refused`, not an error; renewal backoff advances once per failed attempt and is jittered) |
| Review A M3 | 1 | origin/main...HEAD |  | e5fe74a4d6a2c0e7b1faae4656c1700c6d4f57af:ff67d91e98ba47c2bc05802ceb9d27b1172cd74a | CHANGES (opus, via coordinator): F1 MAJOR enroll_url dropped the enrollment listener's port and followed --public-url; F2 MINOR doc claimed a "no enrollment address" reply that is unreachable; F3 MINOR revoke race surfaced as internal. All fixed in 96f0e52 (F1 and F3 test-first, F2 doc) |
| Review B M3 | 1 | origin/main...HEAD |  | e5fe74a4d6a2c0e7b1faae4656c1700c6d4f57af:ff67d91e98ba47c2bc05802ceb9d27b1172cd74a | CLEAN (sonnet, via coordinator): Verify passed (client_enroll_api 5/5, mock enrollment.spec 4/4), no plan drift; F1 MINOR no tdd cycle-log declined (see below) |
| Review A M3 | 2 | M3 | 96f0e52f6cf88014f7404bf10b4ecb2b639b3539 | f70c445268ec3f96e92a483b7af1d2d57f9e0def:96f0e52f6cf88014f7404bf10b4ecb2b639b3539 | CLEAN (sonnet re-review of the fix diff, via coordinator) |
| Review B M3 | 2 | M3 | 96f0e52f6cf88014f7404bf10b4ecb2b639b3539 | f70c445268ec3f96e92a483b7af1d2d57f9e0def:96f0e52f6cf88014f7404bf10b4ecb2b639b3539 | CLEAN (same sonnet re-review) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M3 | B | F1 no `tdd/cycle-log.md`; red-before-green not observable for T033/T035/T037/T038 | Not fabricated: those tests and their code landed in one commit (69b6640) and the red runs were not recorded when they happened, so writing red evidence now would be invented. The only red runs actually observed are the review fixes: `enroll_http::tests` (2 of 4 failed on the old `endpoints_of`: public-URL path and port, bracketed IPv6; message `left: "https://orch.example/base/v1/enroll"`), and the F3 test, which did not compile before `RevokeTokenRefusal::from_revoke` existed. Both were committed with their fix in 96f0e52. |
| M2 | A | renew.rs proof(): daemon cannot verify the orchestrator holds the CA key on the local socket | By design (research R12): the local-socket link has no TLS; the socket owner is the trust there, and FR-017's server proof comes with #1730's TLS link. Docs reworded to say so. |
| M2 | A | link.rs renew reply uses send().await, not try_send | A dropped reply would strand the daemon on an old cert after the orchestrator moved the link identity; the send is bounded by the writer's liveness timeout, and renewals are now limited by not_due. |

## Handover

M3 PR #2186 squash-merged as b9fd89a09 (2026-12-06). Reviews: A (opus) CHANGES (1 MAJOR enroll_url port, 2 MINOR) fixed; round 2 (sonnet) CLEAN; B CLEAN, its tdd cycle-log MINOR declined. CI blockers on the way: a main bug (terminal output stall, fixed by #2192/PR #2194); #2174 replaced SettingsDialog with the Settings page, so the enrollment component test, mock and stack e2e now open Settings › Daemons via helpers `openSettings(page, "daemons")`, and times use `formatDateTime` (no toLocaleString). One sandbox_real_limits failure passed on re-run. Next: close unit (T040). Open follow-ups stay in *Follow-ups not done* (enroll does not say to set `[daemon] id`; link listener cannot use the built-in CA's files on a first start). Branch claude/project-thread-sguqmg holds this ledger.

## Open escalation

None.

## Follow-ups not done

- Found by the M3 stack e2e (fixed here): `tls_link` ran the SQL-backed revocation check on the runtime's thread, so every TLS link with the SQL store was refused as `revoked` (fail closed); now on a blocking thread, with a regression through `tests/orchestrator_tls` (its `Revoked` source refuses an async caller like the store).
- Fixed in the close PR: `micold-daemon enroll` now prints a comment telling the user to set `[daemon] id` to the enrolled id (a `[daemon]` header would duplicate the user's table; asserted in `enroll_cli`, not e2e-covered).
- Not fixed, left on purpose (close): the link listener's files are checked when it binds, before the built-in CA creates `server.crt`/`ca.crt` on a first start. A fix means reordering listener startup around CA creation (config validation, bind and `load_or_create` live in three modules) and deciding which SAN the link listener's server certificate gets: a design change, not a small contained one. Link listener files are checked when it binds, so the built-in CA's `server.crt` and `ca.crt` do not exist on a first start: `scripts/local-stack.sh` runs the orchestrator once to create them (documented there).
- The kind e2e of T038 is not a separate spec: the same flow runs on the process stack (CI `client-e2e-stack`); a kind run needs the chart to enable `--enroll-listen` (not done).

- 2026-12-04 M2 part 2: merged origin/main e5d705f (#1730 M1, PR #2158) into the branch with a merge commit. Protocol 98 (#1730) -> 99 (M2 renewal); schema_hash, roundtrip pin, mock MOCK_PROTOCOL_VERSION (now exported; daemons.test.tsx reads it). Daemon link: `dial::steady_link` carries both resumable conns and renewal; `spawn_link` behind `spawn_certified`/`spawn_bounded`. R12 unchanged: #1730 M1 adds resume/acks only, the daemon's link dial still has no TLS (no rustls in orchestrator_link), so the server-proof note stands until a TLS link lands.

- Close unit left undone: tdd T045 (Postgres cases need a database: CI), T046 (fixed sleeps, no flake seen), T047 (LOW), T048 (no node_modules here; M3's gate ran jest/Playwright green). Cloud: no fresh-context reviewer agent was available, so the close diff got a forked `code-review` (medium): one important finding (a `[daemon]` header in the snippet would duplicate the user's table) fixed; nits noted. Converge: all T001-T039 ticked, every FR traced by the milestone reviews; no unbuilt behaviour found. plan-drift: false `MISSING` on contracts, unplanned paths accepted in drift-M1.md and drift-M2.md.
