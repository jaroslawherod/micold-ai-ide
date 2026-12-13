# Autopilot ledger — #1731 orchestrator-enrolls-daemons

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 1731 — issue #1731 "feat: the app enrolls the daemons it manages (private key unreadable by sessions)"; labels: effort:high, flow:feature, in-progress
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1731
- **Worktree branch**: feat/1731_triage-app-enrolls-daemons
- **Started**: 2026-12-08
- **Phase**: implement M1
- **Next step**: continue M1 from the Handover (review fixes, gate, PR)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2312 | design PR | merged | c3addaf3f924f3a60cd545c107db909bf7f674da |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T011, T013–T015, T017, T018 | full | host provisioning: token minted, config + token delivered, spike and licence check recorded | | pending |
| M2 | T012, T016, T040 | full | delivered host daemon enrolls itself at start | | pending |
| M3 | T019–T026, T041–T043 | full | SSH, container, pod delivery | | pending |
| M4 | T027–T033 | full | sessions cannot read key/token (Landlock) | | pending |
| M5 | T034–T039 | light | Settings → Daemons form and state | | pending |

## Decisions

- Clarify round 1 (agent-resolved, spec.md Clarifications): FR-010 deliver-only (specs/orchestrator out of scope); FR-011 refuse `daemon_enrolled` until revoked; FR-012 placement in the request, nothing stored. No requirement added, so no further round.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| 1 | implement M1 | Category 5: a fourth unit part for M1? | Dispatch part 4 to finish M1 and open its PR | user | user reply `1` |
| 2 | implement M1 | Category 5: a fifth unit part for M1? | Dispatch part 5; rebase onto origin/main first; owner allows pushing own feat/1731_* branch and recording the tree for the gate hook, CI as the full gate | user | user reply `option 1` + push permission |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 0e653b4ca8afcdd01dd67d0fc1a748ff72863994 | 84e350b67b252732094e4ba3f2c037e907972144:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 1 MAJOR (fixed) |
| Spec | 2 | fix diff | 0e653b4ca8afcdd01dd67d0fc1a748ff72863994 | 2ab18f449fb42d7c43e4251093ce9d8f15a7dd70:0e653b4ca8afcdd01dd67d0fc1a748ff72863994 | CLEAN (3 MINOR; wording fixed, prose only) |
| Spec | 2 | spec.md | 6b6ebe269748a7c54ae3b4840eaef55d2a9f7a33 | 2ab18f449fb42d7c43e4251093ce9d8f15a7dd70:0e653b4ca8afcdd01dd67d0fc1a748ff72863994 | CLEAN |
| plan | 3 | plan artifacts | 3775a117669c0f73847f0df84e897a1d575477bb | a3776e8a77baa8ce7b8a43d5832fce9503a84488:4a4cbf08b5f65f1aba1423ea7f1afcf43d314d0a | CLEAN |
| tasks | 1 | tasks | 2d8c7fb788cc2c4539e2e1401766f32575dd7427 | ff591577163d96497da672feb8bacecf5cd4e3e5:28e3e3c77dc73142f6e0b664941441312bd9858d | CHANGES (all fixed, prose only) |
| tasks | 2 | 2312 | fb823560657a1db78d0e9507b7f4c4d80cd0b84b | 841e33eb88caa3198d052dd00e31ba7677e9e1d4:fb823560657a1db78d0e9507b7f4c4d80cd0b84b | CLEAN |
| A M1 (code-review high, opus) | 1 | origin/main...HEAD | c4052ef9a16ddc2aa6432d6857a4ac1784d9bc92 | fc13f80b9f0199c2eb267e14a0ad50e1ed632cf9:c4052ef9a16ddc2aa6432d6857a4ac1784d9bc92 | CHANGES: 5 MAJOR, 3 MINOR (open, see Handover) |
| B M1 (conformance, sonnet) | 1 | origin/main...HEAD | c4052ef9a16ddc2aa6432d6857a4ac1784d9bc92 | fc13f80b9f0199c2eb267e14a0ad50e1ed632cf9:c4052ef9a16ddc2aa6432d6857a4ac1784d9bc92 | CHANGES: 3 MAJOR (1 declined), 2 MINOR (open, see Handover) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1 | B | F1: no test refuses provision_daemon for viewer/operator | Wrong: commit c6e2bda6f adds `provision_daemon` to `an_operator_or_a_viewer_is_forbidden_every_enrollment_request_and_nothing_changes` in tests/client_enroll_api.rs; it passes (forbidden, nothing created). |

## Handover

Unit M1 part 4 (implement), context ~150k. Branch rebased on origin/main (main took migrations 0013/0014: ours is now 0015, fixtures v0015), commits local, **not pushed**, no PR. Done in part 4: `provision_daemon` added to classify KINDS (was refused `unknown_type`), `render_daemon_toml` now renders a whole host daemon.toml (schema, [daemon] name/kind, [listen] socket auto, [orchestrator]), API types regenerated (`MICOLD_NO_BUILD_LOCK=1 scripts/api-types.sh`, needs `pnpm install` first), cargo fmt, T001-T018 (M1 range) ticked, R3 spike outcome recorded (identity_guard probe green on host). Green: core lib provisioning/classify/messages, daemon tests provision_daemon (9), enroll_secret_scan (2), client_enroll_api (5), main identity_guard, orchestrator store suite. Environmental in this host (outside the diff; CI decides): `ws_review::an_unchanged_file_cannot_be_marked...`, `ws_review_pr::a_comment_is_anchored...` fail; `restart::the_orchestrator_hosts_no_session...` fails only when run beside ws_review (child-count race), passes alone. core `process::tests::*` 2 failures likewise environmental.
Next step: (1) fix clippy error `unnecessary use of get(id).is_none()` at crates/micold-daemon/src/orchestrator/enroll_api.rs:244 (scoped gate red only on it so far). (2) Fix review A MAJORs: F1 provision_api.rs:131 serialise provisioning per daemon id (per-id async mutex in Provisioner) and unique temp names; F2 render `id = <daemon id>` in [daemon] (enroll.rs:482 says orchestrator refuses otherwise), add `id` to the render test's key list; F3 enroll_api.rs:248 pass `matches!(states.get(id), Some((CertState::Valid, _)))`, add a list test for a revoked daemon; F4 enroll.rs:482 record `note_refusal` for every Refused after the row lookup (IdMismatch, CA sign, redeem), test it; F5 db/auth.rs:1240 newest token per bound id: tie-break by insertion order or prefer the pending row (memory store too). MINORs (optional): F6/F7 identity_guard pre_exec safety and ancestor rights (M4 wires it; record as follow-up), F8 dedupe write_private/create_private_dir with startup_script.rs:216/231. (3) Review B MAJORs: F2 no tdd/cycle-log.md: write specs/1731-orchestrator-enrolls-daemons/tdd/cycle-log.md recording that the wip parts bundled tests and code (state honestly; tests confirmed red where seen: client_enroll_api provision_daemon -> unknown_type, render test parse failure), F3 write drift-M1.md listing UNPLANNED paths with reasons (`scripts/autopilot/plan-drift.sh`), incl. store_suite.rs in place of orchestrator_store_enroll.rs; MINOR F4 directory.rs ~359 move `provisioner()` above enrollment_now's doc; F5 T015 not pushed on the feed: record in drift-M1.md (client re-reads details; M5 re-reads after its own provision reply) and amend T015 text. (4) Review A round 2 (sonnet, fix diff via `review-snapshot.sh diff fc13f80b9f0199c2eb267e14a0ad50e1ed632cf9:c4052ef9a16ddc2aa6432d6857a4ac1784d9bc92`), review B round 2 (its own MAJORs fixed), scoped gate, full gate (`mise run gate` detached; cargo is off PATH: `mise exec --`; the repo flock is congested, MICOLD_NO_BUILD_LOCK=1 is fine), record verdicts, push, PR `feat(1731): provision a host daemon: token minted, config and token delivered (#1731)` ending `Refs #1731`; PR body: container Landlock probe left to CI's sandbox job, enrollment state not pushed on the feed. Set this section to `None.` in the first commit of the next part.

## Open escalation

None.

## Follow-ups not done

- Verified: the issue's "existing delivery (#1526-#1528)" has no caller since #1959 removed micold-client; spec Background records it. The clarify unit decides FR-010.

- tasks review round 1 (opus): 3 MAJOR + 3 MINOR, all fixed (T043 added, T022 files, T033 guide, T017 order, paths, Satisfies); fixed, prose only (task wording), no round 2.
- M1 part 4: rebased onto origin/main; main shipped migrations 0013_task_book and 0014_handover_notes (#2309), so this flow's migration is now `0015_enrollment_refused` with seed fixtures `v0015.sql` (v0013 fixtures are main's).
