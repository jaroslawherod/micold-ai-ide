# Autopilot ledger — #1730 tls-websocket-resumable-link

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 1730 — issue #1730 "feat: daemon link over TLS WebSocket — reconnect, resumable streams"; labels: effort:high, flow:feature (in-progress added)
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1730
- **Worktree branch**: claude/project-thread-jjgqxi
- **Started**: 2026-12-04
- **Phase**: design-pr
- **Next step**: design PR merge, then milestone M1
- **Environment note**: fell back from no-mise cloud (preflight failed: no mise, gh porcelain refused); proceed under cloud overrides: scripts/gate.sh instead of mise, only `gh api` REST works, merge main in never rebase/force-push, wipe target/ if disk is short.
- **Coordination**: #1729 (CA, enrollment) is built in a parallel thread; no 1729 spec on origin/main or any remote branch at 2026-12-04. This spec consumes only files (`[orchestrator]` of #1728, listener cert/key/client-CA) and a revocation trait; align names when 1729's spec lands. Aim for 3-4 milestones.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2146 | design | open (draft) | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | resume on Unix carrier, wire 98 | — | planned |
| M2 | T016–T031 | full | TLS WebSocket carrier with mTLS | — | planned |
| M3 | T032–T036 | full | both-carrier proof, SC-001..003, SC-005 | — | planned |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| #2146 | design | open (draft) | — |

## Handover

None.

## Open escalation

None. (Q1 carrier choice is on a card for the user; applied provisionally, see Decisions.)

Note: M1 (15 tasks) and M2 (16 tasks) exceed ~10; kept whole: M1 is foundational+US3 with one deliverable, M2's stories share one carrier that cannot ship half-built.

## Follow-ups not done

