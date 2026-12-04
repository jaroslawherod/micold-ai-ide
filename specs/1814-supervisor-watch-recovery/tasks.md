# Tasks: Autopilot supervisor M3: watch loop with automatic recovery of dead and stuck sessions

**Input**: `/specs/1814-supervisor-watch-recovery/` (plan.md, spec.md, data-model.md, contracts/recover-cli.md, research.md, quickstart.md)
**Tests**: required (Constitution I): every implementation task is preceded by its failing fixture case, in the same milestone.
**Format**: `[ID] [P?] [Story] description with file path`. `[P]` = different files, no dependency.

Files: `R` = `scripts/autopilot/supervisor-recover.sh`, `S` = `scripts/autopilot/supervisor.sh`, `L` = `scripts/autopilot/supervisor-ledger.sh`, `T` = `scripts/tests/supervisor-recover.test.sh`, `K` = `.claude/skills/autopilot-supervisor/SKILL.md`.

## Phase 1: Setup and Foundational (the classifier shell)

- [x] T001 Create `scripts/tests/supervisor-recover.test.sh` (T): `check` helper, mktemp ledger, builders for run-status JSON, `list_sessions` JSON (array and `{sessions}`), and *Interventions* rows; first case: `supervisor.sh recover` without a known subcommand exits 2 (fails: no `recover`).
- [x] T002 Add `scripts/autopilot/supervisor-recover.sh` (R) with the `recover_cmd` dispatcher (`limits|classify|record|escalation`, unknown exits 2), source it from `scripts/autopilot/supervisor.sh` (S), add the `recover)` case and the usage line.

## Phase 2: User Story 1 + 5 (P1) - classify dead, healthy and foreign runs; first nudge and over-cap (stateless rules) 🎯 MVP

**Goal**: `supervisor.sh recover limits|classify` answers the stateless rules of data-model.md *Decision order* rows 1-9 (no rows: first nudge, restart below the cap, `clear-resume` with no row), from fixtures.
**Independent test**: `scripts/tests/supervisor-recover.test.sh` cases for rules 1-9 and 11.

- [x] T003 [US1] Failing cases in T for `recover limits`: three lines with `default`/`env` sources, env override of each limit, non-numeric or zero value exits 2 naming the variable (FR-015).
- [x] T004 [US1] Failing cases in T for argument and input handling of `recover classify`: missing `--run`/`--branch`/`--now` or run-status without `.state` exits 2; sessions as array and as `{sessions}`; missing file, invalid JSON and empty array print `none sessions-unreadable`; negative ages clamp to 0 (FR-014, Edge Cases).
- [x] T005 [US1] [US5] Failing cases in T for the early rules: `done` prints `none done` even when the session is absent; foreign `parent` prints `none foreign` with `--me`; `dead-no-ledger` within Grace `none grace`, past it `report lost-grace`; `blocked` prints `report blocked` before dead; `asking` prints `route asking` (FR-001a, FR-008, FR-013).
- [x] T006 [US1] Failing cases in T for the dead rule: session absent, `lifecycle` stopped, and empty `--session` print `restart dead` with no restart rows; never `restart` on an unreadable list (FR-002, FR-003 classification).
- [x] T007 [US2] [US4] [US5] Failing cases in T for the live rules with no rows: `stuck` prints `nudge stalled-first`; `running` idle past the dwell limit with `last_activity` prints the same, without `last_activity` it is `none healthy`; `context_tokens` above the cap prints `clear-resume over-cap`, absent field never; healthy run prints `none healthy` (FR-004, FR-007, FR-009).
- [x] T008 [US1] Implement `recover limits` and the stateless rules of `recover classify` in R (reads run-status and sessions with `jq`, bash 3.2, fixed reason words); make T003-T007 pass (FR-001, FR-002, FR-004, FR-008, FR-009, FR-014, FR-015).

**Checkpoint (M1)**: the classifier answers every stateless rule from fixtures.

## Phase 3: User Story 2, 3, 6 (P1/P2) - the ladder over *Interventions* rows, record and escalation

**Goal**: ladder position derived from rows so a restarted supervisor continues it; `recover record`; `recover escalation` text; `escalated`/`recovered` marker.
**Independent test**: the ladder cases of T (rows with fixed times).

- [x] T009 [US6] Failing cases in T for `sl_intervention_add` and `recover record`: creates `## Interventions` with its header when missing, appends exactly `| <branch> | <epoch> | <kind> |`, one row per call, prints the row; a `|` in the branch, a non-numeric epoch or an unknown kind exits 2 and writes nothing; `supervisor.sh` run-row parsing ignores the section (FR-010).
- [x] T010 [US2] [US3] Failing cases in T for the stall ladder: no rows `nudge`; nudge younger than the dwell limit `none stalled-wait`; older `interrupt-resume stalled-nudged`; interrupt younger `stalled-wait`; older `escalate stalled-spent`; then `none escalated`; a newer `since` restarts at `nudge`; a second episode escalates again; rows before the episode start do not count; an idle run whose `last_activity` lies within 60 s after our newest row stays in the same episode, later activity resets it; over cap while stalled takes `clear-resume` at once; `over-cap-done` once a row at or after `since` exists (FR-005, FR-006, FR-007, FR-011).
- [x] T011 [US1] [US3] Failing cases in T for deaths: restarts below the cap print `restart dead`; at the cap `escalate dead-cap`; with an `escalate` row at or after the newest `restart` row `none escalated`; the second death-escalation fixture adds a `restart` row by hand after the cap and expects `escalate dead-cap` again; restart count spans the whole life; after `recovered` has added its `restart` row a later death escalates again (FR-006, FR-011).
- [x] T012 [US6] [US3] Failing cases in T for `--escalated yes` on a healthy run printing `none recovered` (and `no`/absent `none healthy`), for the marker never suppressing an escalation, for `record` then re-classify giving the next rung (US6.2), and for `recover escalation`: first line `#<issue> <branch>: no convergence (<reason>)`, the `limits:` line, then one `<epoch> <kind>` line per row oldest first, only that branch's rows (FR-006, FR-010, FR-015).
- [x] T013 [US6] Add `sl_intervention_add` to L next to `sl_interventions` and implement `recover record` in R; make T009 pass (FR-010).
- [x] T014 [US2] Extend `recover classify` in R to read the branch's rows with `sl_interventions`: episode start (with the 60 s reaction window for idle runs), stall rung derivation, `escalated` dedup by row and `over-cap-done`; make the T010 cases pass (FR-005, FR-006, FR-007, FR-011).
- [x] T015 [US1] [US3] In R: restart counting over the whole life, the cap, `dead-cap` escalation and its row dedup, `recovered`; make the T011 and the classify part of T012 pass (FR-006, FR-011).
- [x] T016 [US3] Implement `recover escalation` in R; make the escalation case of T012 pass (FR-006, FR-015).

**Checkpoint (M2)**: the whole decision table of data-model.md is covered by fixtures.

## Phase 4: Skill, docs and end-to-end fixture (all stories)

**Goal**: the skill uses the classifier on every wake; quickstart passes.
**Independent test**: `scripts/tests/supervisor-recover.test.sh` and `scripts/tests/supervisor.test.sh`.

- [x] T017 [US1] [US2] [US4] [US5] Failing grep cases in T over `K`: *Recover* section names the order (ownership check via `runs-of-parent.sh --check`, `run-status`, `classify`, re-read and classify again, `record`, effect, Note on failure), ascending issue order, no watcher when no run is `starting` or `running`, `--orphans` and `removed` parents reported and never acted on, an unreadable list takes no action; *Restart* step 4 no longer turns a dead `running` row into `lost` but calls *Recover*; the replaced *Report* sentence; *Watcher* runs recovery after any exit of `supervisor-watch.sh`, `CEILING` included; `not_found` blanks the Session cell; `recovered` after `dead-cap` records a `restart` row; `clear-resume` sends `/clear` and, after the send returns, the resume prompt; no `read_session_output` (FR-001a, FR-012, FR-013, FR-016, Edge Cases).
- [x] T018 Edit the case "skill does not unblock or restart a reported run" in `scripts/tests/supervisor.test.sh` so it keeps forbidding unblocking but allows the recovery restart.
- [x] T019 [US1] [US2] [US3] [US4] [US5] [US6] Add the scripted multi-wake fixture case in T for SC-001..SC-006 (dead, stalled three wakes, over cap, 50 healthy wakes with 0 records, foreign rows, escalated) asserting rows equal actions (SC-001..SC-006).
- [x] T020 [US1] [US2] [US4] [US5] Write the *Recover* section in K (effects table of contracts/recover-cli.md, fixed nudge text, `restart` sets Session, clears Note and drops the route; failure leaves the row and a Note; `not_found`, `recovered` and `clear-resume` handling); make the *Recover* cases of T017 pass and, with T021, the T019 fixture (FR-003, FR-013, FR-016).
- [x] T021 [US1] Replace *Restart* step 4 and the *Report* sentence in K and edit *Watcher* to run recovery on every wake; make the rest of T017, T018 and T019 pass (FR-001a, FR-012).
- [x] T022 [P] Update `.claude/skills/speckit-autopilot/rules/supervised.md` (one line: the supervisor may restart a dead run with the resume prompt) and the pointer line in `.claude/skills/speckit-autopilot/README.md` (Constitution VII; no user-guide page: tooling only, label `docs-not-needed`).
- [x] T023 [US1] Run quickstart A and B (`supervisor-recover.test.sh`, `supervisor.test.sh`); fix what fails, touching only R, L, K and T; the quickstart C hand walk-through is the close unit's.

## Dependencies and order

T001 → T002 → T003-T007 (parallel) → T008. M2 needs M1 (T013 needs T002, T014-T016 need T008, T009-T012 need T001). M3 needs M2 (the skill calls `record` and `escalation`). Tests are before the implementation they cover in every milestone.

## Implementation Strategy

MVP: M1 (the classifier answers the stateless rules). Then M2 (state), M3 (skill and docs). Each milestone is one PR; `main` stays green and shell-only.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Pure classifier for stateless rules 🎯 MVP

- **Tasks**: T001–T008
- **Deliverable**: `supervisor.sh recover limits` and `recover classify` print the action and reason for every stateless rule (done, foreign, grace, unreadable list, dead, blocked, asking, over cap, healthy, first nudge) from fixtures.
- **Satisfies**: US1 classification, US4, US5; FR-001, FR-002, FR-004 (first nudge), FR-007 (choice), FR-008, FR-009, FR-014, FR-015
- **Verify**: `scripts/tests/supervisor-recover.test.sh`
- **Depends on**: —
- **Tier**: full

### M2 — Ladder over Interventions rows, record and escalation text

- **Tasks**: T009–T016
- **Deliverable**: `recover record` writes *Interventions* rows, `recover classify` derives the ladder from them (nudge, interrupt-resume, escalate once per episode, restart cap, over-cap-done, recovered) and `recover escalation` prints the report text.
- **Satisfies**: US1.4, US2, US3, US6; FR-005, FR-006, FR-010, FR-011
- **Verify**: `scripts/tests/supervisor-recover.test.sh` (ladder, death and escalation cases)
- **Depends on**: M1
- **Tier**: full

### M3 — Skill and docs: recovery on every wake

- **Tasks**: T017–T023
- **Deliverable**: the `autopilot-supervisor` skill recovers dead and stuck runs on every wake (ceiling included) with the ownership check, re-read before effect and failure handling; the quickstart fixture passes SC-001..SC-006.
- **Satisfies**: FR-001a, FR-003, FR-012, FR-013, FR-016; Edge Cases; SC-001..SC-006
- **Verify**: `scripts/tests/supervisor-recover.test.sh && scripts/tests/supervisor.test.sh` (quickstart A, B)
- **Depends on**: M2
- **Tier**: full

## Phase 5: TDD remediation

Verdict FAIL (tdd/verification.md): T024-T027 cleared at close (SC-004 literal rows, M1/M2 red recorded, Grace and 60 s edge cases, both mutants now killed); T028 (test-helper tidy, no behaviour) left as a follow-up. Finding numbers refer to that report.

- [x] T024 [US6] Finding 1 (HIGH): in `scripts/tests/supervisor-recover.test.sh:307-373`, replace the SC-004 `diff` of rows against `$ACTS` by literal expected rows per scenario (sc1 `restart`; sc2 `nudge`, `interrupt-resume`, `escalate`; sc6 `clear-resume`) that do not come from `wake()`'s own variable. Proof: `bash scripts/tests/supervisor-recover.test.sh` is green, and a mutant that makes `classify` return `nudge` for a dead run fails SC-001/SC-004.
- [x] T025 Findings 2 and 6 (TEST_AFTER, no M1 log entry): write the missing red evidence. Replay `scripts/tests/supervisor-recover.test.sh` as of `088525a5c` against the `supervisor-recover.sh` of `c31aa13e0` and the M1 test file against a tree without `recover`, and add `# TDD cycle log, M1` and the real M2 red counts to `specs/1814-supervisor-watch-recovery/tdd/cycle-log.md`. Proof: the log has an M1 and an M2 entry with command and failure counts.
- [x] T026 Finding 3: add cases at age == Grace (`none grace`) and Grace + 1 (`report lost-grace`) near `scripts/tests/supervisor-recover.test.sh:105-107`. Proof: mutant `supervisor-recover.sh:121` `-le` to `-lt` now fails the suite.
- [x] T027 Finding 4: add cases at the 60 s reaction-window edge (activity exactly 60 s after our row stays, 61 s resets) near `scripts/tests/supervisor-recover.test.sh:209-213`. Proof: mutant `supervisor-recover.sh:144` `last - 60` to `last - 59` now fails.
- [ ] T028 Finding 7: fold `rss` into `rs` (default `since`) and drop `cb` in favor of `cls --branch` in `scripts/tests/supervisor-recover.test.sh:16,166-167`. Proof: `bash scripts/tests/supervisor-recover.test.sh` still reports 0 failures and `mise run duplication` does not worsen.
