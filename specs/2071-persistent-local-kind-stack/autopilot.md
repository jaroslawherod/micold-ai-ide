# Autopilot ledger — #2071 persistent-local-kind-stack

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2071 "Local kind stack with the web client keeps its state across restarts" — "where I can start kind with web client and work there with persistent state"; labels: enhancement, flow:feature
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2071
- **Worktree branch**: claude/project-thread-66xe9m
- **Started**: 2026-12-01
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2072 | design PR (spec, plan, tasks) | merged | 6b8cc665a |
| #2077 | M1 (+ #2074 fix) | merged | 5d0292a73 |
| #2080 | M2 | merged | ce46e2d80 |
| #2086 | M3 | merged | 6cae0880a |
| #2089 | red-main fix (chart-local render compare) | merged | 5b861be |
| #2091 | M4 | merged | f4002a381 |
| CLOSE_PR | close PR (converge, tdd-verify rerun, M4 minors, T039–T043) | open | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015 | full | state persists across stop and rerun | #2077 | merged |
| M2 | T016–T019 | full | survives cluster recreation and reboot | #2080 | merged |
| M3 | T020–T026 | full | down and reset commands | #2086 | merged |
| M4 | T027–T038 | full | TDD remediation: FR-011 chart test fixed, live down/reset and SC-003 checks | #2091 | merged |

## Decisions

- M4 (2026-12-02): live `down`/`reset` run after the recreation step, before the EPHEMERAL run (a kept cluster is needed; avoids a fourth `up`). Local-stack test scripts (`local-stack.test.sh`, `local-stack-tools.test.sh`, `local-stack-docs.test.sh`) joined `micold-kube`, pinned in classify-change.test.sh; `mise.toml` deliberately not added.

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| 1 | clarify | Data-dir env var name | `MICOLD_LOCAL_DATA_DIR` | agent | MICOLD_LOCAL_* convention in scripts/local-stack-kind.sh |
| 2 | clarify | down/reset with nothing to remove | idempotent, exit 0 | agent | kind delete cluster semantics; FR-014 guard mechanism deferred to plan |
| 3 | clarify | branch-start.sh skipped | cloud override forbids rebase/reset; no previous PR | agent | unit prompt |
| 4 | plan | Branch reset skipped again | cloud override; no previous PR | agent | unit prompt |
| 6 | tasks | macOS in plan/spec | dropped: Linux only; plan summary lock text fixed to flock | agent | #1897, unit prompt |
| 7 | M1 | Reuse/no-mount and kept messages | name `kind delete cluster --name micold-local` until M3 adds local-stack-down | agent | T015 interim removal; contract messages name M3 commands |
| 8 | M1 | Branch reset skipped | cloud override (no rebase/force-push) | agent | unit prompt |
| 5 | plan | Single-run lock mechanism | `flock -n` on $DATA_DIR/.lock held on an fd; no PID/stale takeover | agent (orchestrator) | plan review rounds 1-3 found races in every mkdir/pid takeover; Linux only (#1897) |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 4025314c1435249831737d36eae2fc11f129ade6 | 278035eb590e824eb2ccc07b248fbc75c1811f95:3fe3a7044ca73301d3b480438e903a6705102064 | CHANGES: 1 MAJOR, 3 MINOR; all fixed |
| Spec | 1 | spec.md | 4025314c1435249831737d36eae2fc11f129ade6 | 278035eb590e824eb2ccc07b248fbc75c1811f95:3fe3a7044ca73301d3b480438e903a6705102064 | CHANGES |
| Spec | 2 | spec.md | 4fe5c63e700400e15d89b2c3be0e46cab6d6d233 | - | CLEAN (scoped, sonnet) |
| Plan | 1 | plan.md, research.md, data-model.md, contracts/, quickstart.md | 3482fd7c0a169ced47d8e6cda34e5f26edfa4fe3 | f211a725604be14de7cacc003fb3f2d91fbfd71d:7eb499dec2475105e3c25e33af8d9243d36402d1 | CHANGES: 2 MAJOR, 3 MINOR; all fixed |
| Plan | 2 | fix diff (scoped, sonnet) | 46f60bfa906aceedd7f718fe6f39f901f7b5b95c | e795effd11d3090e8d16fc21ed323e8226c6a784:3482fd7c0a169ced47d8e6cda34e5f26edfa4fe3 | CHANGES: 1 MAJOR, 1 MINOR; all fixed |
| Plan | 3 | fix diff (scoped, sonnet) | 992d321085aadb57af037da8a7fd7fb6e7f3224c | 3842ac46638b20535324029de728775cd826596b:46f60bfa906aceedd7f718fe6f39f901f7b5b95c | CHANGES: 1 MAJOR; fixed by redesign (Decision 5) |
| Tasks | 1 | tasks.md, plan.md, spec.md | d1991b97083dbb9737691b0ba30d3b9bb5a4b1b4 | 8c9d55ec5ddc6fb48ca32f5e802bf44764a1cf35:d1991b97083dbb9737691b0ba30d3b9bb5a4b1b4 | CHANGES: 3 MAJOR, 2 MINOR; all fixed (lock moved to fixed per-cluster path, plan+research updated) |
| Tasks | 1 | tasks.md, plan.md, spec.md | d1991b97083dbb9737691b0ba30d3b9bb5a4b1b4 | 8c9d55ec5ddc6fb48ca32f5e802bf44764a1cf35:d1991b97083dbb9737691b0ba30d3b9bb5a4b1b4 | CHANGES |
| M1 snapshot | - | origin/main...22f3a18b8 (M1 diff + 4b4105e56) | 22f3a18b818f256c4acf7407f4847c02af2eae4b | tree 0465b5d57d1d81f20acede5ec2929ba2875d14fa | pending: reviews A and B (orchestrator) |
| Diff A | 1 | M1 | 22f3a18b818f256c4acf7407f4847c02af2eae4b | origin/main...22f3a18b8 | MINOR-ONLY: 3 MINOR; F1 F2 fixed in 864a1617e, F3 left for M2 |
| Diff B | 1 | M1 | 22f3a18b818f256c4acf7407f4847c02af2eae4b | origin/main...22f3a18b8 | CHANGES: 3 MAJOR, 2 MINOR; all fixed in 864a1617e (drift-M1.md, tdd/cycle-log.md) |
| Diff A | 1 | M3 | 4dd8684f9c6e601cae680ca6ba9a158ee85cfafa | 804b77f44dc9d5ec6801e7f639cc887ea2c4fe6a:4dd8684f9c6e601cae680ca6ba9a158ee85cfafa | CHANGES: 1 MAJOR, 2 MINOR; all fixed (--entrypoint sh, find -delete, ancestor-of-HOME refusal) |
| Diff B | 1 | M3 | 4dd8684f9c6e601cae680ca6ba9a158ee85cfafa | 804b77f44dc9d5ec6801e7f639cc887ea2c4fe6a:4dd8684f9c6e601cae680ca6ba9a158ee85cfafa | CHANGES: 3 MAJOR, 2 MINOR; all fixed (cycle-log M3 rows with after-the-fact red, drift-M3.md, Verify green with /usr/bin first, SC-003 note) |
| Diff A | 2 | M3 fix diff 4dd8684f9..d2f18f55b (scoped, sonnet) | d2f18f55bd6d3b5ef7c463abcdeb7edaaccfa187 | 4dd8684f9..d2f18f55b | CLEAN |
| Diff B | 2 | M3 fix diff 4dd8684f9..d2f18f55b (scoped, sonnet) | d2f18f55bd6d3b5ef7c463abcdeb7edaaccfa187 | 4dd8684f9..d2f18f55b | CLEAN |

## Declined review findings

- M2 Review A nit (EXIT trap prints "kept cluster" after the not-Ready error; EPHEMERAL deletes the cluster): declined, the same trap runs for every failure path and EPHEMERAL deleting is its documented meaning.
- M2 Review A nit (`mise run local-stack-down` does not exist yet): kept, T016 and the contract require the wording; M3 adds the task.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

- Close (2026-12-02): plan-drift M1 recorded in drift-M1.md, M2 drift recorded in new drift-M2.md (postgres.password), M3 none. speckit-tdd-verify verdict FAIL (tdd/verification.md, F1 HIGH: chart-local.test.sh FR-011 case skips on PRs and fails on main, so the live kind job did not run on main for M1/M2). Remediation T027–T038 cut as M4. Converge not run: verification covered unbuilt work; rerun at next close.

- Close 2 (2026-12-02): speckit-converge: converged (FR-001..FR-015 present; no tasks appended). speckit-tdd-verify rerun: FAIL on history only (15 TEST_AFTER rows, not repairable from squashed history; accepted for close), remediation T039–T043 done: T039 CI evidence in tdd/cycle-log.md, T040 M4 minors F1–F3 committed, T041 exit code pinned (mutant caught), T042 docs code-block check (prose-only copy fails), T043 `--set hostData.path=`. N6 (FR-004 sessions/worktrees not checked live) left: the client API cannot create a session (see T014 note). Diff review not run by a fresh subagent: this unit had no Agent tool; CI's helm and kind jobs validate the chart and live changes.

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- M3: switch the kept and no-mount messages to `mise run local-stack-down`/`-reset` (contract wording): done in M3.
- M3 reviews A and B round 1 run by the orchestrator on 4dd8684f9; findings fixed. Round 2 CLEAN (scoped, sonnet, d2f18f55b). Gate: script tests only (no Rust changed, mise and shellcheck absent).
- T026 live SC-003 timing: comes from CI's `local-stack-kind` job on PR #2086 (no kind in the cloud).
- T014 live check: the client API cannot create a session, so SC-001 is checked by a Postgres marker row and the daemons surviving stop and rerun, plus Postgres files in the data dir.
- Review A F3 (M1): done in M2 T018 (the live check deletes the cluster, reruns, asserts the marker row).
- Commit 4b4105e56 (orchestrator, #2074 podman-docker) rides in the M1 PR; local-stack-kind.test.sh missing-tool case now ignores its `docker --version` probe.
