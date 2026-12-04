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
- **Phase**: implement (M3)
- **Next step**: milestone M3 (T033-T039)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2159 | M2 | open (draft) | |
| #2153 | M1 | merged | 04b7c66cc |
| #2145 | design | merged | 797fdc24e |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T019 | full | CA core + token enrollment over HTTPS endpoint and `micold-daemon enroll` | #2153 | merged 04b7c66 |
| M2 | T020–T032 | full | Renewal, revocation disconnect, identity from cert, CA doc | #2159 | #2159 | merged eed9787a7 |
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
| Review A M2 | 1 | origin/main...HEAD | dfd37c3e3 | | CHANGES: 6 important, 4 nit (code-review high, forked). Fixed: revoke race before register_link (re-check after registration), renew resend vs slow reply (wait 2x liveness deadline), two-file swap (.next then rename), version-incompatible peers never challenged, link closes at cert expiry (revoke always has a serial), log wording, idempotent revoke + publish before audit, shared hex/certificate_der helpers, renewal before halfway refused (not_due). Declined 2 (see below) |
| Review M2 | 2 | origin/main...HEAD |  |  | CHANGES: 2 MINOR fixed (a refusal before any challenge is `Handshake::Refused`, not an error; renewal backoff advances once per failed attempt and is jittered) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M2 | A | renew.rs proof(): daemon cannot verify the orchestrator holds the CA key on the local socket | By design (research R12): the local-socket link has no TLS; the socket owner is the trust there, and FR-017's server proof comes with #1730's TLS link. Docs reworded to say so. |
| M2 | A | link.rs renew reply uses send().await, not try_send | A dropped reply would strand the daemon on an old cert after the orchestrator moved the link identity; the send is bounded by the writer's liveness timeout, and renewals are now limited by not_due. |

## Handover

M2 PR #2159 squash-merged as eed9787a7 (2026-12-04). Reviews: A (opus) CHANGES fixed; round 2 (sonnet) 2 MINOR fixed (version refusal before challenge, renewal backoff once + jitter). Also fixed a real M1 bug: csr_der trimmed whitespace-valued trailing bytes off binary DER CSRs (~2% refused, flaked a_tampered_csr test). Merged #1730 M1 (TLS WS link); protocol now 99. Declined, still open: no server proof on daemon link dial (R12, daemon dial has no TLS yet); renew reply bounded send().await. Next: milestone M3 (T033-T039). Merge approval and cloud recipe as before: squash via gh api PUT pulls/<n>/merge with sha on green CI and clean review.

## Open escalation

None.

## Follow-ups not done

None.

- 2026-12-04 M2 part 2: merged origin/main e5d705f (#1730 M1, PR #2158) into the branch with a merge commit. Protocol 98 (#1730) -> 99 (M2 renewal); schema_hash, roundtrip pin, mock MOCK_PROTOCOL_VERSION (now exported; daemons.test.tsx reads it). Daemon link: `dial::steady_link` carries both resumable conns and renewal; `spawn_link` behind `spawn_certified`/`spawn_bounded`. R12 unchanged: #1730 M1 adds resume/acks only, the daemon's link dial still has no TLS (no rustls in orchestrator_link), so the server-proof note stands until a TLS link lands.
