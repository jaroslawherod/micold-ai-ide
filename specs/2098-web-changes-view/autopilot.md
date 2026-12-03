# Autopilot ledger — #2098 web-changes-view

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2098 "Web client: check a repository's git changes" (M1 backend: two read requests on daemon and orchestrator WS API reusing micold-core::review; M2 web client Changes view, en+pl, jest and e2e). labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2098
- **Worktree branch**: claude/project-thread-3a09mn
- **Started**: 2026-12-03
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2099 | design (draft) | merged | 14c50d2ef746c6021ff8a1fbe9fc454da52fd0e9 |
| #2103 | M1a daemon change reads | merged | 99163ec |
| #2109 | M1b relay, client API, protocol package | merged | 82fe5b3 |
| #2110 | M2 web Changes view | merged | 43e230fb5dc0c49767d0be0f72a548816f5118d9 |
| #2116 | M3 Refresh, stale, failures | merged | 67b759531931a55dff19e0b0e2b0eae3bb4dad45 |
| #2119 | close: TDD remediation, spec Closed | open | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1a | T001–T012 | full | Daemon answers ChangeList/ChangeDiff reads (core ahead_behind, wire types, change_reads, dispatch, protocol 91) | #2103 | merged |
| M1b | T013–T019 | full | Orchestrator relay, client-API kinds, api-types, packages/protocol listChanges/fileDiff | #2109 | merged |
| M2 | T020–T032 | full | Changes view: header, list, diff, entry, en+pl, jest, stack e2e, user guide | #2110 | merged |
| M3 | T033–T037 | full | Refresh, stale/offline and per-reason failure states, e2e and guide additions | #2116 | merged |

Milestone note: US1 and US2 are both P1 and span M1 (data) and M2 (view), as plan.md decided; M1 is the MVP backend. Plan deviations (tasks review round 1): M1 split into M1a/M1b (plan's own split, 22 tasks), US3 cut into M3; the `docs/daemon.md` note is in M1a.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec A | 1 | spec | f5d369d8603c89ebc21ac52f80a0b5b1ea3f48e8 | 021ebb5670f2be1f1bfff2cad641c67ccfa866f4:f5d369d8603c89ebc21ac52f80a0b5b1ea3f48e8 | CHANGES: 3 MAJOR (M5 overlap, file cap, PR badge state) + 3 MINOR; all fixed |
| Plan | 1 | plan | 6b33344ddca672d18713223775b33d4788ddde55 | 0247df5001c0b21fc77b16ea5e18f941cba753ed:6b33344ddca672d18713223775b33d4788ddde55 | CHANGES: 3 MAJOR + 3 MINOR; all fixed |
| Plan | 2 | plan (scoped 43fd4ad0c..e7c1c17c2, sonnet) | e7c1c17c2903711f1609c4fdfddd0e11b67eec50 | - | CLEAN; round-1 F1-F6 fixed; 2 MINOR applied (R2b file_diff/classify_all unborn HEAD; plan Testing and Principle I name the no-commit and mapping tests) |
| Spec A | 2 | spec (scoped f5d369d86..9568122366, sonnet) | 9568122366 | - | CLEAN; round-1 F1-F6 fixed; 2 MINOR applied (FR-004a counts, FR-007 badge state) |
| Tasks | 1 | design | 37d07ec16855e94fe89d0f0d787878438891ade1 | - | CHANGES: 5 MAJOR (dispatch order, [P] clash, M1 too big, US3 bundled, Verify) + 3 MINOR; all fixed (M1a/M1b/M2/M3, T001-T037 renumbered) |
| Tasks | 2 | design (scoped abbbdac25..0c67da37a, sonnet) | cf519fd5726c4225737092b17aba00f4ebef58dd | - | CHANGES: 1 MAJOR (pnpm filter name) + 1 MINOR (M1b Satisfies); both fixed, mechanical. Merged without a round 3 (jaro approved the merge) |
| Review A (code) | 1 | M1a | dd7425ec12fb2492f38166665456d835755aae28 | - | CHANGES: 2 MAJOR (forced diff over frame cap, ignored FIFO/large file read), 2 MINOR; all fixed in dd7425ec12fb2492f38166665456d835755aae28 |
| Review B (conformance) | 1 | M1a | dd7425ec12fb2492f38166665456d835755aae28 | - | CHANGES: 3 MAJOR (drift-M1a.md, T010 path and Verify, cycle-log), 2 MINOR; all fixed in dd7425ec12fb2492f38166665456d835755aae28; F5: two root-only settings tests fail on the base too, unrelated |
| Review A (code) | 2 | M1a | dd7425ec12fb2492f38166665456d835755aae28 | - | MINOR-ONLY: 2 MINOR logged as follow-ups |
| Review B (conformance) | 2 | M1a | dd7425ec12fb2492f38166665456d835755aae28 | - | CLEAN |
| Review A+B (scoped, sonnet) | 2 | M2 | 134fc2bd10fb015285e70fa7965086c419dbe716 | 370bb3c0be5d9de2f52b4decc50f634aa677399f:134fc2bd10fb015285e70fa7965086c419dbe716 | CLEAN |
| Review A (code) | 1 | M2 | bdfdbd44b393494790383e11882951e175713efb | - | CHANGES: 4 MAJOR (e2e ArrowDown, listbox focus, changesOf not cleared, e2e duplicate project) + 2 MINOR; all fixed in 134fc2bd10fb015285e70fa7965086c419dbe716 |
| Review B (conformance) | 1 | M2 | bdfdbd44b393494790383e11882951e175713efb | - | CHANGES: 4 MAJOR (drift-M2, task names, SC timings, cycle-log) + 1 MINOR; all fixed in 134fc2bd10fb015285e70fa7965086c419dbe716 |
| Review A+B (scoped, sonnet) | 2 | M2 | 134fc2bd10fb015285e70fa7965086c419dbe716 | 8fee1453c47b88b4db3574dca258878caa435529:0898d428930d9ccaf93d4e027b09d8f05f7ffc2c | CLEAN |
| Review A (code) | 1 | M3 | 516d363899e0a66ce7ade8f01200f3321a01a2b3 | - | CHANGES: 3 MAJOR (Refresh drops Show anyway, badge not re-read, transient failure wipes list), 3 MINOR (stale diff, reaped pid, ledger row); all fixed test-first in 516d363899e0a66ce7ade8f01200f3321a01a2b3 |
| Review B (conformance) | 1 | M3 | 516d363899e0a66ce7ade8f01200f3321a01a2b3 | - | CHANGES: 3 MAJOR (drift-M3.md, local-stack shell test, M3 cycle log), 1 MINOR (US3 e2e order: kept last, already adds the project itself when run alone); MAJORs fixed in 516d363899e0a66ce7ade8f01200f3321a01a2b3 |
| Review (close) | 1 | close diff (PR #2119) | 6524d3d9b | - | CHANGES (orchestrator-dispatched reviewer): MAJOR Status Closed vs verify FAIL, T043/T044 open; MINOR T042 postcard assertion. Fixed: T043 not_a_repository, T044 reworded, postcard assertion, Status reworded; verify re-run still FAIL (F1, F2) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Notes

- M1a: T010's test lives in `crates/micold-daemon/tests/change_reads.rs` (socket-level, wired in Cargo.toml), not in server.rs tests. Added `RelPath::from_wire`, `GitCli::has_head`. `branch-start.sh` could not read #2099's state (gh porcelain refused); the merge SHA is an ancestor of HEAD.

- M1a round 1: `micold-core --test main` `settings_refuses_save_over_failed_read` and `settings_write_is_logged` (unreadable-file cases) fail in the root sandbox, unrelated to the diff (no settings code touched); also fail with the round-1 changes stashed.

- M1b: the `list_changes` answer is `type:"change_list"`, not `changes` (the feed's unsolicited batch already owns `changes`); `ServerBody::ChangeList`, contract updated. The relay reuses `Self::github` for its 30 s deadline and detail-as-reason mapping; no review round was run in this cloud thread (no orchestrator-dispatched reviewers yet), so Review A/B for M1b are pending.

- M2 review fixes (A1-A6, B1-B3): `changes.spec.ts` was never executed locally; CI `client-e2e-stack` must show it green (it also asserts SC-001/SC-002 as real timings now). Web lint, typecheck, jest and `diff-coverage --lang web` (99%) green. Reviews re-run by the orchestrator.


- M3 (T033-T037, base 43e230f): offline keys on `daemon_unreachable`; per-reason messages via `changesErrorKey` (changes.reason.*), unknown reasons fall back to `errorKeyOf` (no-access refusal = standard text). T036 stops the daemon alone: `scripts/local-stack.sh` writes `<dir>/daemon.pid` and, with `MICOLD_LOCAL_DAEMON_OPTIONAL=1`, keeps the stack up when only the daemon exits. changes.spec.ts US3 not run locally (CI only). Jest 582/582 green, lint and typecheck green; cargo untouched. Reviews A/B pending (orchestrator).


## Open escalation

None.

## Follow-ups not done

- Close unit: TDD verify still FAIL after round 1 (F1: 22 behaviors with no recorded red, T045; F2: T038 declined). Open: T045, T046, T047, T048, T049, T050, T051 (no-access user, `git_failed`, `timeout` at the relay). This cloud unit had no subagent tool to hand them to workers. Spec Status is `Shipped … TDD remediation pending`, not Closed.

For the orchestrator: update the #2061 M5 inventory (specs/2061-web-desktop-parity spec.md:265, FR-040, plan) so M5 no longer lists the changed-file list and per-file diff; they ship in #2098. Cloud overrides: no mise (use scripts/gate.sh), gh via `gh api` REST, merge main in never rebase, web diff-coverage 80%, check latest dep versions.

- M1a round 2 MINOR (not changed): a forced diff of a deleted file or a huge historic blob is read into memory by `git diff` before `wire_weight` refuses it (memory only, nothing is sent).
- M1a round 2 MINOR (not changed): an untracked FIFO or device answers `git_failed` "not a regular file" instead of an empty diff.

- M2: Jest tests for useChanges run through `ChangesView.test.tsx` (no separate useChanges.test.ts). The stack e2e `changes.spec.ts` was written but not run here (no stack build in the cloud container); CI's client-e2e-stack runs it. Not run: `cargo nextest`, `mise run gate` (no mise). Web: lint, typecheck, jest all green. Reviews A/B pending.

- M2 red CI (PR #2110, stack e2e): hypothesis, not confirmed by a run: `changes.spec.ts` clicked `getByTestId("location-changes").first()`, which is the seeded demo project's row (MICOLD_LOCAL_DEMO=1), not the added repository's. Fixed by scoping to the added project's `project-section`; the spec now attaches the `changes-view` text on failure.
