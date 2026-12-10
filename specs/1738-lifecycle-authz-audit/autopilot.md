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
- **Phase**: tasks
- **Next step**: design PR #2314 open, rebased head re-reviewed (scope 2314, round 3 CLEAN after rebase onto newer main) (tasks review CLEAN round 2; specs-only gate green, full gate left to CI); after it merges, milestone M1 (T001–T009)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2314 | design (spec, plan, tasks) | open | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T009 | full | Viewers are refused the 4 lifecycle requests (role before visibility); operator/owner relayed; user guide roles text | — | pending |
| M2 | T010–T016 | full | start/stop/restart and every role/visibility refusal leave one audit row (user actor, no prompt, audit failure harmless) | — | pending |
| M3 | T017–T021 | full | worktree create audited once (ok/failed/busy), even after the socket closes | — | pending |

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

- The client API has no delete-worktree or delete-session request; when one is added it needs a
  lifecycle rule (spec FR-004).
- Token, upstream and project audit rows still name `client:<role>`; only lifecycle rows name the
  user (plan research R4). Moving the others to `lifecycle_actor()` is a separate change.
