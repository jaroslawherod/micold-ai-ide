# Autopilot ledger — #1738 lifecycle-authz-audit

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: `/speckit-autopilot #1738`; labels: flow:feature, effort:low, in-progress
- **Kind**: feature
- **Effort**: low
- **Supervised**: no
- **Issue**: #1738
- **Worktree branch**: feat/1738_triage-web-lifecycle
- **Started**: 2026-12-08
- **Phase**: milestone M1 (review)
- **Next step**: M1 (T001–T011) implemented and checked locally; reviews A and B, then PR; after it merges, M2 (T012–T016)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2314 | design (spec, plan, tasks) | merged | 1fc4d963c3f0d68e42c8413419773e0634a24164 |
| #2692 | rescoped design (audit only, D10) | merged | 52a01eb066a0a88d641d0c9090e7b28113b8a12a |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T011 | full | start/stop/restart and every role/visibility refusal leave one audit row (user actor, no prompt, audit failure harmless) | #2695 | in review |
| M2 | T012–T016 | full | worktree create audited once (ok/failed/busy), even after the socket closes | — | pending |

The first design had M1 = the viewer role gate; #1736 delivered it (D10). The old M1 code is kept
only as the git tag `1738-m1-old`, never restored. Old M2/M3 are now M1/M2.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Which role may create/start/stop? | Operator and owner; viewer refused | agent-resolved | specs/orchestrator/spec.md FR-019; Role docs in crates/micold-core/src/orchestrator/auth.rs |
| D2 | spec | Which outcomes are audited? | ok, refused, failed; audit failure logged, never undoes the command | agent-resolved | specs/orchestrator/spec.md FR-020; specs/1722-rn-client-k8s/spec.md FR-020; tokens.rs audit() precedent |
| D3 | spec | Is restart_task a lifecycle command? | Yes, it starts a session again; fourth command | agent-resolved | spec review round 1 F1; messages.rs RestartTask |
| D4 | spec | Who is the audit actor? | The signed-in user when known, else the role (FR-008) | agent-resolved | spec review round 1 F2; ws.rs actor() |
| D5 | clarify | Client disconnects during a worktree create: audited? | Yes, one entry on the outcome; "failed" if it can no longer be learned | agent-resolved | spec SC-003; ws.rs CreateWorktree JoinSet dropped with socket |
| D6 | clarify | Target of a start-session with no session started? | Daemon plus requested project or worktree | agent-resolved | spec FR-005 |
| D7 | clarify | May an operator stop another user's session? | Yes, no per-user session ownership | agent-resolved | specs/orchestrator/spec.md FR-019 |
| D8 | tasks | US2 split? | Yes: M2 (start/stop/restart + refusals), M3 (detached worktree create + guard), split along US2 scenario 1; US2 had 11 tasks | agent-resolved | milestones.md rule 3 |
| D9 | tasks | FR-007 store fault in the test? | A raising BEFORE INSERT trigger on audit_log installed by the seed, not a dropped table (rows stay readable; sqlx applies only unrecorded migrations); plan.md test-layers row updated | agent-resolved | plan.md FR-007 row; db/mod.rs migrate::run_forward |
| D10 | spec | #1736 (be316f946) landed the role rule on main (`ws.rs` `Access::Write if !authz::may_change(role)` → `error {code:"forbidden"}`, before visibility, incl. the four lifecycle requests). Keep #1738's role rule? | No. Drop US1, FR-001..FR-004, SC-001/002 as work (kept as context, error code `forbidden`); #1738 = audit only (US2, FR-005..FR-008, SC-003/004); milestones M2/M3 become M1/M2 (option A) | user | owner decision option A; #1736 be316f946; ws.rs lines 914-920; docs/user-guide/orchestrator-mode.md; origin/main has no lifecycle audit call (`grep` of ws.rs, tokens.rs `audit()`) |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec review | 1 | spec | 2eddfa052d00276be76bf006563d6431e045e7f0 | 1ac08dc78805181d4a890c9522bf6614418a1238:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 3 MAJOR, 2 MINOR |
| Spec review | 2 | spec | 2eddfa052d00276be76bf006563d6431e045e7f0 | d366f36fcf390276c69c2541fa42237e0ed4d601:dcb7e6c541d411e564d3d18b6e5cefeaa6c14952 | CLEAN: 2 MINOR fixed, prose only |
| Plan review | 1 | plan | a26bbb43a6282f8f1e9758412b47aa1715bb794f | ad8fcc468a678f436cc6ee32a5dc632f715138c0:c914cb0914350c27ea168d8067fc6f01c25beea6 | CHANGES: 2 MAJOR, 2 MINOR (all fixed) |
| Plan review | 2 | plan | a26bbb43a6282f8f1e9758412b47aa1715bb794f | fd50d6c6a01bcafd2a376e94890a71cbf422508a:6c7466c5ba3170c43e7e860e9351c9a23fc28d97 | CLEAN: 2 MINOR fixed, prose only |
| Tasks review | 1 | tasks | 3827e801d8d3768cfdcf85fed03fb8345786c687 | ead1592396f95b7b151376ed377d6cd4d5687b46:80fd17c7c8cd61864a09d0d92cf396205c72d0e5 | CHANGES: 2 MAJOR, 2 MINOR (all fixed) |
| Tasks review | 2 | tasks | 3f3f780a143f782b39f9cfd3558b607346428986 | 8eb30cc507a4e406790e46c908886d3225955873:3827e801d8d3768cfdcf85fed03fb8345786c687 | CLEAN: 1 MINOR fixed prose only, 1 MINOR declined |
| Design PR review | 1 | 2314 | 3be78b03353a47b3919b96ef6f1f9f651913235f | 791b73ded80eb9c1e22d3f6c9baff03983bace42:3be78b03353a47b3919b96ef6f1f9f651913235f | MINOR-ONLY: 1 MINOR declined |
| Design PR review | 2 | 2314 | 4a6d7c753828c378b55e039d7cc52adc0c395d1b | 32e5ebd801e272ce4e03285f6fa562c2e1457064:4a6d7c753828c378b55e039d7cc52adc0c395d1b | CLEAN: rebase only, content identical to round 1 head |
| Design PR review | 3 | 2314 | 813042043aac2cdaf165b8a37afeed3cc1118359 | f38d89a96052f64a2c98928ecb4c15083d94de64:813042043aac2cdaf165b8a37afeed3cc1118359 | CLEAN: rebase onto newer main, specs/1738-* content identical to round 2 head, diff vs main touches only specs/1738-* |
| Rescope review (spec, plan, tasks) | 1 | spec,plan,tasks | a7effc4abfd4890c5bb9f2d9b4908a68527bdf7f | 8b48a2e089a86ba28a7ee1f2fca547d4663293e6:a7effc4abfd4890c5bb9f2d9b4908a68527bdf7f | CHANGES: 3 MAJOR, 3 MINOR (all fixed) |
| Rescope review (spec, plan, tasks) | 2 | spec,plan,tasks | a7effc4abfd4890c5bb9f2d9b4908a68527bdf7f | d79945714dc68173af8dce1061626ca192eaa506:a7effc4abfd4890c5bb9f2d9b4908a68527bdf7f | CLEAN: 2 nits (D8 history, long T008 parenthetical) left |
| Review A (code-review high, M1) | 1 | M1 | c308ad9e2330dc6479aa8a85192554461b8dfd52 | (recorded by hand: record-verdict.sh cannot parse this ledger) | MINOR-ONLY: 2 important fixed, nits fixed or declined |
| Review B (conformance, M1) | 1 | M1 | c308ad9e2330dc6479aa8a85192554461b8dfd52 | (recorded by hand: record-verdict.sh cannot parse this ledger) | CLEAN after fixes: 2 MAJOR record gaps fixed (drift-M1.md, gate list) |

## M1 local checks

- `cargo test -p micold-daemon --lib orchestrator::lifecycle`: 7 passed. `--test orchestrator ws_lifecycle`: 8 passed; `ws_stateless_restart`, `ws_viewer`, `ws_session_control`, `ws_drive`: green. Clippy `-D warnings` and `cargo fmt --check` clean.
- `scoped-gate.sh` lib run: 731 passed, 1 failed (`git_credential::tests::get_without_a_file_prints_nothing_and_exits_zero`): the unit's environment carries a GitHub token the test reads; not touched by this diff. CI decides.
- Test-first note: the unit tests and the integration suite were written in the same pass as the code, not seen red first; they assert the contract's exact strings.

## Gates (T001–T011)

- Gates run: `cargo fmt --check` clean; clippy `-D warnings` clean; lib `orchestrator::lifecycle` 8 passed; `--test orchestrator ws_lifecycle` 8 passed (plus ws_stateless_restart, ws_viewer, ws_session_control, ws_drive green); lib scoped run 731 passed, 1 environmental failure (see above).
- Gates excluded: full gate / workspace tests (CI's, unit rules); sandbox, e2e, mutants, macOS cross-check (no cfg(target_os) or sandbox change); visual pass (nothing visible changed).

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| tasks | Tasks review 2 | F2 MINOR: T022 in no milestone | milestones.md rule 4: a Polish that changes no code is left to the close unit |
| design | Design PR review 1 | F1 MINOR: Tasks review 1 Head differs from its Snapshot head | Intended: Snapshot is the tree:head at snapshot time, Head is the head with the round's fixes committed |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- A viewer can still approve an agent's `answer_confirmation` (stop/delete session, delete
  worktree); #1736's gate covers direct write requests only (review A of the old M1, pre-existing).
  Outside this spec.
- The client API has no delete-worktree or delete-session request; when one is added it needs the
  same audit.
- Token, upstream and project audit rows still name `client:<role>`; only lifecycle rows name the
  user (plan research R4). Moving the others to `lifecycle_actor()` is a separate change.
