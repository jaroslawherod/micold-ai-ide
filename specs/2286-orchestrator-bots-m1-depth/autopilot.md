# Autopilot ledger — #2286 orchestrator-bots-m1-depth

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Epic #2286, milestone M1 only ("depth and roles in the daemon"), chosen by the user:
  setting `orchestrator.max_depth` (default 3, hard maximum 4); creation of a worktree or session
  whose parent chain would exceed it is refused with a clear reason; `neighbourhood` reports `depth`
  and `role` (bot, lead, worker); test: in-process daemon test for the refusal and for
  neighbourhood. M0 and M2 to M6 out of scope. labels: enhancement, effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: yes
- **Issue**: #2413 (M1a of epic #2286)
- **Worktree branch**: feat/2413_depth-limit-for-orchestrator-roles
- **Started**: 2026-12-09
- **Phase**: done
- **Next step**: handoff (close PR #2686: the orchestrator waits on CI and merges; the run ends with it)

Note: PR #2287 (M0 skill, not this run's) squash-merged as 6e84226ec. The branch was recut on
2026-12-09 as feat/2286_m1-depth-limit from origin/main with this run's spec, clarify and plan
commits cherry-picked; the old branch feat/2286_epic-... is abandoned. The untracked
`.orchestrator/` in the worktree is the M0 bot's ledger, not this run's: leave it alone (it makes
`branch-start.sh` refuse as DIRTY, so units skip it).

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2328 | design (spec, plan, tasks, milestones) | merged | 99799fb55 |
| #2535 | M1 (T001–T016, T028) | merged | 9860f9862 |
| #2605 | M2 (T017–T021, T029) | merged | 80f2ba377 |
| #2678 | M3 (T022–T025, T030) | merged | f4d9e8d85 |
| #2686 | close (T026–T027, TDD audit, spec Closed) | open | — |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T016, T028 | full | agent tools refuse worktrees/sessions deeper than `session.max_depth` with `depth_limit`; links store depth | #2535 | done |
| M2 | T017–T021, T029 | full | `neighbourhood` reports `max_depth`, `depth`, `role`; bot skill uses them | #2605 | merged |
| M3 | T022–T025, T030 | light | live edit of `session.max_depth` in force within 5 s; invalid edit kept out, `last_error` V20 | #2678 | merged |

Polish T026–T027 changes no code: left to the close unit. M1 holds Foundational (10 tasks) plus
US1 (6 + T028); the story itself is under 10 tasks, so it is not split. Behavior ids `[A*]`/`[U*]`
of `tdd/test-list.md` mark the tasks (speckit-tdd-plan); the suite baseline is left to M1.

## Tasks (M2)

| Task | Assignee | Model, effort | Executes | State | PR | Gates run | Gates excluded |
|---|---|---|---|---|---|---|---|
| T017 | M2 unit | opus, high | unit | done | — | mcp_depth_limit red 8/9 then green; `--test mcp` 314 passed at d7535095a | workspace tests, mutants, sandbox: CI |
| T018 | M2 unit | opus, high | unit | done | — | `cargo check --tests -p micold-e2e`: ok | e2e-kind: needs a kind cluster, CI run-e2e |
| T019 | M2 unit | opus, high | unit | done | — | fmt ok, clippy core+workspace ok (scoped-gate), `--test mcp` 314 passed at d7535095a | workspace tests, mutants, sandbox: CI |
| T020 | M2 unit | opus, high | unit | done | — | `check-doc-set-complete.sh`: complete; core tests 1 host-only red (terminal_history_store 0700, as M1) | workspace tests: CI |
| T021 | M2 unit | opus, high | unit | done | — | `check-doc-set-complete.sh`: complete; review A (skill text) | workspace tests, mutants, sandbox: CI |
| T029 | M2 unit | opus, high | unit | done | — | A6–A10 green (`mcp_depth_limit`), A11 by review A | workspace tests, mutants, sandbox: CI |

Planned gates: T017, T019, T029 scoped-gate (fmt, clippy, tests of micold-daemon) and `cargo test -p micold-daemon --test mcp mcp_depth_limit`; T018 `cargo check --tests -p micold-e2e` (e2e-kind excluded: needs a kind cluster, CI `run-e2e` runs it); T020 scoped-gate (micold-core) + `check-doc-set-complete.sh`; T021 `check-doc-set-complete.sh` (docs only, no build). Full gate, mutants, sandbox: CI.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Role meaning | positional: bot depth 0, worker at max, lead between ("may create children") | agent-resolved | spec.md#Assumptions |
| D2 | spec | Does the limit bind the user's own app actions? | no, agent tools only | agent-resolved | spec.md#Assumptions |
| D3 | clarify | Name and place of the depth setting (FR-001) | `session.max_depth`, daemon-wide; not `[orchestrator]` (presence means linking, O1 requires url, L2) and not per project | agent-resolved | docs/user-guide/daemon-configuration.md#orchestrator; daemon_config/validate.rs O1, L2 |
| D4 | clarify | Restart needed to change it? | no: `[session]` is live; invalid edit keeps last good config and reports `last_error` | agent-resolved | docs/user-guide/daemon-configuration.md#loading-and-live-reload |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | design | 6aab37405a16476b992063594fbc756924530ac1 | 21557ff6c127d4384746fc886ecc2b48de7f5fb0:51004082a7c6e6d5af5da69d99a371a639cbd5eb | CHANGES: 1 MAJOR, 2 MINOR (all fixed) |
| Spec | 2 | design | 6aab37405a16476b992063594fbc756924530ac1 | 1bf0355090521f62d13270bda7ac4cc076f9226b:6aab37405a16476b992063594fbc756924530ac1 | CLEAN |
| Plan | 1 | design | 6da6a6c537420542e0986451eb3b62833f5f4050 | 65663575de8eb6277145f84db5f4c3d71d723636:c4a1274f5e6e1b82baf8ee590fb55e5fc2050c52 | MINOR-ONLY: 3 MINOR (backfill in retire, literal dir_name before depth, relocation test), fixed prose only |
| Tasks | 1 | design | faeb64a882ca6ca28d1b0db9404265d2ddf6d3fc | 7ea24b22172b6b8e633d7da6f5c37ed004db4a6a:faeb64a882ca6ca28d1b0db9404265d2ddf6d3fc | CHANGES: 3 MAJOR (M3 Verify target, e2e Verify skips without kind, T022 fixture), 3 MINOR; all fixed |
| Tasks | 2 | fix diff | e619a047c973383957bd4736157bbefc7f027f89 | 3400fc49e56ba8c199900564630b601e8745a3c6:e619a047c973383957bd4736157bbefc7f027f89 | CLEAN |
| Plan | 1 | design | e619a047c973383957bd4736157bbefc7f027f89 | 65663575de8eb6277145f84db5f4c3d71d723636:c4a1274f5e6e1b82baf8ee590fb55e5fc2050c52 | MINOR-ONLY (re-recorded after cherry-pick, content identical) |
| PR review | 1 | 2328 | a195b01b62c7ba9b3b5a251ce7bca4f6427b8ef4 | ac21b1f11a9878b6dc5f9362a3437152b974588e:a195b01b62c7ba9b3b5a251ce7bca4f6427b8ef4 | CLEAN (tasks rubric, PR head check) |
| M1 review A | 2 | M1 | 15a9fac920326d7f4b69b02199810a39fbf2b899 | 3d1daf0a73ccac6d4ed5b7934dcea4dd2f4429c2:b3a8d7d430171f5d9a639bcab6bf0f37ff715519 | MINOR-ONLY: 1 MINOR (link error names next step), fixed |
| M1 review B | 1 | M1 | 15a9fac920326d7f4b69b02199810a39fbf2b899 | 3d1daf0a73ccac6d4ed5b7934dcea4dd2f4429c2:b3a8d7d430171f5d9a639bcab6bf0f37ff715519 | CHANGES: 1 MAJOR (no drift-M1.md), 2 MINOR; all fixed in drift-M1.md |
| M1 review B | 2 | M1 | 15a9fac920326d7f4b69b02199810a39fbf2b899 | f68bbf0e37e994bcf6f17ef6c47b8c94d68eeb06:15a9fac920326d7f4b69b02199810a39fbf2b899 | CLEAN: plan-drift clean, mcp_depth_limit 7 passed |
| M1 review A | 3 | M1 | 59697837705d184371fcbe203c62e189ef732bf3 | 06a31225865b31d441e3ba7e037285e70bc74f47:59697837705d184371fcbe203c62e189ef732bf3 | CLEAN: CI red fix (test call site from main adapted to Placement), not counted |
| M1 review B | 2 | M1 | 59697837705d184371fcbe203c62e189ef732bf3 | 06a31225865b31d441e3ba7e037285e70bc74f47:59697837705d184371fcbe203c62e189ef732bf3 | CLEAN: re-bound after CI test-compile fix; plan-drift clean at this head |
| M2 review A | 1 | M2 | d7535095a55d87b99fabfce812dfe7efd7d4b980 | 6f1293680893e00c574f0579918c9cb873d3d68e:d7535095a55d87b99fabfce812dfe7efd7d4b980 | CLEAN: 3 MINOR (skill limit vs max_depth wording, worker line at d >= limit and depth= floor, test link helper), all fixed |
| M1 review A | 4 | M1 | a29169a91218dae4d499cebf6858a9d228818b17 | 0a1bfd51b2b7c0886e2b99045522d294bbec44d1:05778ad3fce5f218d97b79a0df1c980a1577f50a | CLEAN: mutants red fix (test pins > at depth == max; mutant >= fails it locally), 1 MINOR declined, not counted |
| M2 review A | 1 | M2 | 00b9dfa00599d245138ccb8a509364b909f32465 | 6f1293680893e00c574f0579918c9cb873d3d68e:d7535095a55d87b99fabfce812dfe7efd7d4b980 | CLEAN |
| M2 review B | 1 | M2 | 827a0229db17501e76177e0fd7e77fea79560329 | ee2424b187639e510f6f703b4d4cdae66ec1ffd3:827a0229db17501e76177e0fd7e77fea79560329 | CLEAN: 1 MINOR declined (line wrap in SKILL.md); Verify mcp_depth_limit green, plan-drift covered by drift-M2.md |
| M2 review A | 1 | M2 | 827a0229db17501e76177e0fd7e77fea79560329 | 6f1293680893e00c574f0579918c9cb873d3d68e:d7535095a55d87b99fabfce812dfe7efd7d4b980 | CLEAN: re-bound after merging origin/main (no M2 file changed by the merge) |
| M3 review A+B | 1 | M3 | 7b2c8bd8adeb968106dfec9b0369d31c029aad18 | 87e1a4dd37b6fee5eeac310fb49268660b5ea548:7b2c8bd8adeb968106dfec9b0369d31c029aad18 | CHANGES: 2 MAJOR (cycle-log, mutation proof) fixed, 2 MINOR |
| Close review | 1 | 2686 | 577156cd8c2829026921f2b2ac980fd8894ab626 | e55123626e104f34686a0cc066688d31e3814d63:770869294e704a27fc770925d8c6347d491c46f2 | CHANGES: 3 MAJOR (stale suite result, waiver overclaim, FAIL verdict vs waivers) fixed; F4, F6 MINOR fixed; F5 MINOR declined |
| Close review | 2 | 2686 | 577156cd8c2829026921f2b2ac980fd8894ab626 | 7023bfd8a5348619eda878827a8c89e91e0ffdf1:577156cd8c2829026921f2b2ac980fd8894ab626 | CLEAN: 1 MINOR (M1 ledger note says identical to origin/main) left as the M1 record |

- M1 review A (code-review high, opus) round 1, snapshot `c15577a9756443661fee66b39ef6c7b68a6110d2:9d57a2e5450ed5a1909c93c2e64b8d9318140faa`: CHANGES. F1 MAJOR fixed (no-session create_worktree now fails when a requested parent link cannot be written, `try_record_worktree_parent` -> service_error); F3 MINOR fixed (e2e test renamed); F2, F4 MINOR declined (see below). Round 2 (sonnet): MINOR-ONLY, fixed. Review B (sonnet) round 1: F1 MAJOR (no drift-M1.md) fixed by drift-M1.md; round 2 CLEAN.

## Declined review findings

- M1 A1 F2 (unresolvable caller worktree placed unlinked at depth 1): matches spec FR-002 and `place` doc: an unknown caller worktree is depth 1 and never refused.
- M1 A1 F4 (e2e leaves depth-* worktrees in the shared clone): MINOR; same as `mcp_structured.rs`, which also leaves its worktrees; stamped names never collide.
- M1 A4 F1 (at-max create_session asserts only `!= depth_limit`, not the occupancy category): MINOR; the depth check runs before policy, mode and occupancy, so any other outcome proves it was passed; kills the mutant as is.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M2 | B | F1 MINOR: one new line in `orchestrator-bot/SKILL.md` (~113) wraps past 100 columns | Taste: the file has over 40 lines past 100 columns; no wrap width is enforced |
| close | close review | F5 MINOR: also assert `out["max_depth"] == 3` in the scope test | The maximum is pinned by A6 and `an_unknown_worktree_answer_carries_the_maximum`; a wrong maximum already breaks the exact role table |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- M1 CI red (run 49325043241, `mutants on the diff (2/4)`): MISSED mutant tools.rs:2513 `>`->`>=` killed by `a_session_at_exactly_the_maximum_is_not_refused_for_depth` (a29169a91). The shard was also cancelled by the job's `timeout-minutes: 45`: 4 daemon mutants in the shard, baseline ~13 min (480 s build + 284 s test), first mutant done 25 min later; the 2nd was still running at 45 min. Structural (daemon rebuild + suite per mutant vs 45-min cap), not a flake; more shards or a longer cap would fix it, out of this PR's scope.
- M1 local reds for the PR body: `terminal_history_store` 0700/0600 fails on this host because `/tmp` is mode 2777 (setgid inherited, gives 0o2700), not umask (0022); test and impl identical to origin/main; a separate origin/main checkout could not be made (worktree creation blocked in the unit).

- `.orchestrator/` (the M0 bot ledger, untracked, not this run's) made the worktree dirty, so
  `branch-start.sh` refused; the rebase onto origin/main was run by hand instead.
- Close: tdd-verify FAIL (test-after A12–A17, A4, U27, U7; A11 review only), waived in `tdd/test-list.md` *Waivers*; R3, R7 and the vacuous role check fixed. Left for a later touch: R4 (`Live::new` fixed 300 ms sleep), R5 (A16 test uses `create_session`, A16 text says a create at depth 3), R6 (A15 does not check the list), R9 (duplicate relocation test, eager tests). `speckit-converge`: UNBUILT none. plan-drift M1–M3 clean.
- `mise run test-scripts` fails on case "a row outside the section does not count" of
  `scripts/tests/check-criteria-observables.test.sh` (want exit 1, got 0). The branch changes no
  script; the failure comes from origin/main as of 2026-12-09.

- M3 review A+B (sonnet, combined) round 1: CHANGES: F1 cycle-log entry (added), F2 mutation proof (done, in cycle-log), F3 MINOR Drop abort (added), F4 plan-drift MISSING only because uncommitted; `daemon_config/mod.rs` untouched as T024 was confirm-only. M3 gates run: scoped-gate (core and daemon lib: 712 passed, 1 failed `git_credential::tests::get_without_a_file_prints_nothing_and_exits_zero`, environment-dependent, untouched code; left to CI), `--test main max_depth` and `--test mcp max_depth` green; excluded: e2e, sandbox, visual (no UI).
