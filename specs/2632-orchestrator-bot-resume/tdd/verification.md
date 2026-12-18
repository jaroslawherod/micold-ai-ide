---
feature: 2632-orchestrator-bot-resume
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # resolved: no override, no preset
verified_at: 68b7a7962 # M1 squash 2d9ae824e merged; pre-squash history read from 00e5c8b45..269ff5f29
behaviors: 8 # 7 on the list plus the review-fix round
proven: 7 # U1, U2, A1..A5 for their original cycles; B1 is not applicable
likely: 0
test_after: 1 # unlisted review-fix round (12eaf147b): tests and source changed together, no red logged
no_test: 0
high_smells: 1
criteria_total: 18 # FR-001..FR-018 (SC-001..SC-005 and the US scenarios are listed under traceability)
criteria_covered: 6 # FR-002..006 and FR-018 through the script entry point; FR-009, 014, 015 only partly
mutation_score: 71 # 15 of 21 killed, deliberate mutants, scope bot_ledger.py only, no tool
mutants_survived: 6 # 1 equivalent, 5 real (findings 4, 6, 7, 9)
suite: autopilot-bot-ledger 65 ok, queue 33 ok, schema 254 ok, schema-drift 13 ok, bot-status 11 ok, 0 failed; about 15 s in total
---

# TDD verification: `/coordinator resume` (#2632, M1)

**Verdict: FAIL.** `scripts/tests/autopilot-queue.test.sh:72` no longer tests anything (it greps for a temp-file
prefix the code stopped using), and most functional requirements (the resume skill prose) have no test at all.

The audit was not independent in the sense that no one else wrote the tests, but it was read cold: every test and
source file was re-read at `68b7a7962`, and the pre-squash branch history was used for ordering. Stage that fails:
question 4 (coverage of requirements) and, inside question 2, one weakened existing test. Question 1 (test first)
holds for the first cycles; question 3 (strength) is mostly good.

## Test-first evidence

History is not squashed on the branch (`00e5c8b45..269ff5f29`), so ordering is checkable.

| Behavior | Class | Evidence |
|---|---|---|
| U1 `owner` validates / non-string refused | PROVEN | cycle 1 red recorded (`want [valid bot-ledger] got [invalid ...]`); `59f84d837` has the two test edits, schema, `formats.md` in one commit. The "non-string refused" case passed first time for the wrong reason, which the log says; it fails for the type now. |
| U2 `owner` leaves status unchanged | PROVEN | cycle 1 red recorded, same commit |
| B1 lock and write moved to `bot_ledger.py` | NOT_APPLICABLE | structural move, existing `autopilot-queue.test.sh` is the characterization; but see findings 1 and 3 |
| A1 `select` | PROVEN (original cycle) | cycle 3 red (22 of 27 failed against a stub); `93234d1a3` adds test and source together |
| A2 `owner` | PROVEN (original cycle) | same commit and red |
| A3 `restarts`, A4 `row`, A5 `event` `note` `tick` | PROVEN (original cycle) | cycle 4 red (18 of 58 failed); `fad5a87f9` adds test and source together |
| Review-fix round `12eaf147b`: non-UTF-8 and directory ledgers in `select`, `owner` needs `--live-sessions`, `event` refuses unknown unit, `row` keeps text/string fields as given, bad number refused, dead class | TEST_AFTER | tests (`autopilot-bot-ledger.test.sh:65-67, 93-94, 131, 135-137`) and source (`bot_ledger.py:56,109,203-212,251-252`) change in one commit; `tdd/cycle-log.md` has no cycle 5 and no red for any of them. The commit message says "review A round 1". |

Skill prose (T007, T009, T010: `resume.md`, `SKILL.md`) has no behavior id and no test by design (plan.md, Constitution
Check, Principle I). See traceability.

Existing tests changed by the feature: `autopilot-schema.test.sh` +3 lines, `autopilot-bot-status.test.sh` +4 lines,
both additions only; no assertion was removed or loosened in either. `autopilot-queue.test.sh` was not edited, which is
the problem in finding 1. No skip, exclusion or threshold change anywhere in the range.

## Findings

| # | Severity | Finding | Evidence |
|---|---|---|---|
| 1 | HIGH | Weakened existing test, by omission. `queue.py` wrote temp files as `.queue-*.tmp`; the moved `write()` now uses `.ledger-` and `autopilot-bot-ledger.test.sh:160` was updated to match, but the queue suite still counts `^\.queue-` and so passes whatever `queue.sh` leaves behind. Before: could fail on a leaked temp file. After: always `0`. PR 2707 review B says the prefix was "fixed", for one suite only. | `scripts/tests/autopilot-queue.test.sh:72`; `scripts/autopilot/bot_ledger.py:35` |
| 2 | HIGH | Requirements with no test: FR-001, 007, 008, 010, 011, 012, 013, 016, 017, SC-002, SC-005 and every User Story 1 and 3 scenario beyond selection live only in `resume.md`/`SKILL.md` prose. The plan exempts prose from automated tests and relies on quickstart scenarios, but the rubric fails a criterion without a test and the PR itself says B4, B5, B6, B7c and B9 were not run ("left to the coordinator"). | `specs/.../plan.md:58`; PR 2707 body; `.claude/skills/coordinator/resume.md` |
| 3 | HIGH | Completion claims with no evidence. T008 (run B1, B4, B9), T009 (B2, B3) and T010 (B5, B6, B7, B7b, B7c, B8) are ticked `[X]`; the PR records only the script parts of B1, B2, B3, B7, B7b and B8 and says B4, B5, B6, B7c, B9 were not run. No behavior on the test list backs T007, T009, T010. | `tasks.md` T008, T009, T010; PR 2707 "Quickstart results" |
| 4 | HIGH | Survivors inside DONE behaviors (the moved write path, B1/A5): dropping `os.chmod(tmp, ... st_mode)` and dropping the temp-file cleanup on a failed write each pass all five suites. A ledger would silently lose its file mode; a failed write would leak `.ledger-*.tmp`. Both predate the move but were carried into the new shared module with no test. | `bot_ledger.py:39` (M14), `bot_ledger.py:41-44` (M15) |
| 5 | MED | Review-fix round has no cycle-log entry or red (see TEST_AFTER row). Cases themselves look sound. | `tdd/cycle-log.md` ends at cycle 4 |
| 6 | MED | `--pr` accepts a leading `#` (`.lstrip("#")`) with no test; the contract says `<n>`. Mutant survived. | `bot_ledger.py:245` (M16), `autopilot-bot-ledger.test.sh:129` uses `77` only |
| 7 | MED | `doc.setdefault("units", [])` in `locked_update` is untested: no case uses a ledger without a `units` key (`units` is `required: false`). Without it `row` and `event` would index a missing key (inferred from `doc["units"]` at lines 230 and 251, not run). | `bot_ledger.py:61` (M17); every fixture has `units` or none exercises `row`/`event` |
| 8 | MED | The write section (lines 100-160) is one shared ledger mutated in sequence; later cases depend on earlier ones, for example the message `events[3]` at line 132 depends on three events appended at 126-127. Reordering or deleting a case breaks distant ones. | `autopilot-bot-ledger.test.sh:126-132, 134-139` |
| 9 | LOW | `--me` is stripped in `cmd_owner` but only the empty case is tested; whitespace padding is not. Mutant survived. | `bot_ledger.py:166` (M20), test line 95-96 |
| 10 | LOW | Real clock for the date in the note test (`today="$(date -u +%F)"`), flaky within a second of midnight UTC. | `autopilot-bot-ledger.test.sh:148-149` |
| 11 | LOW | Several `ok` lines assert two behaviors joined with `:` or `|` (a non-UTF-8 file and a directory; exit code and unchanged owner; two output fields), so a failure does not name which half broke. | test lines 66, 68, 94, 128 |
| 12 | INFO | Skill prose that is the product (`resume.md` 78 lines) has no mechanical check at all, not even a lint that `SKILL.md` links to it or that the `bot-ledger.sh` commands it names exist. | `.claude/skills/coordinator/resume.md` |

Smell catalogue result for the three test files: no assertion-free, tautological, doubled-subject, over-mocked,
vacuous (other than finding 1), conditional-logic, skipped or snapshot smells. The tests call the real
`bot-ledger.sh` entry point against real temp ledgers and the real schema, and the "refusal changes no file" checks
compare checksums and mtimes, which is the strong form. The enum list in the `state=bogus` case is read from
`enums.yml`, the same source the schema uses, which is acceptable (it follows the data, not the code). Style matches
the profile's "shell-script tests: plain bash in `scripts/tests/*.test.sh`, pass/fail counters". Properties: isolated
(own `mktemp -d`), deterministic apart from finding 10, fast (3 s), concurrency covered with six parallel writers.

## Mutation results

No mutation tool applies to shell and Python in this repo (profile: `cargo mutants` only), so these are deliberate
mutants, one at a time, each restored with `git checkout` and the tree confirmed clean and green afterwards (65 ok
and 0 failed in bot-ledger, 33 ok in queue). Scope: `scripts/autopilot/bot_ledger.py`, 21 mutants applied (a 22nd
pattern did not match and applied nothing), run against bot-ledger, queue, schema and bot-status suites. This is a
sample, not exhaustive: `queue.py`, `bot-ledger.sh` and the skill prose were not mutated.

| Mutant | Behavior | Survived | Judgment |
|---|---|---|---|
| M1 rank ascending instead of latest first | A1 | No | caught (8 cases) |
| M2 mtime tie-break reversed | A1 | No | caught |
| M3 drop the `time is None` sort pass | A1 | Yes | equivalent: the next sort already maps `None` to the minimum time |
| M4 `HELD` never returned | A2 | No | caught |
| M5 `OWN` branch removed | A2 | No | caught |
| M6 `write()` skips validation | A4, A5 | No | caught (17 cases) |
| M7 no `flock` | A5, B1 | No | caught by concurrency cases in both suites |
| M8 restarts ignores the unit | A3 | No | caught |
| M9 restarts counts any event kind | A3 | No | caught |
| M10 `event` skips the unit check | A5 | No | caught |
| M11 `row` allows `queue` | A4 | No | caught |
| M12 `row` allows `unit` | A4 | No | caught |
| M13 tie line condition inverted | A1 | No | caught |
| M14 drop `os.chmod` of the temp file | B1 | Yes | real, finding 4 |
| M15 drop temp cleanup on failure | B1 | Yes | real, finding 4 |
| M16 `--pr` no longer strips `#` | A5 | Yes | real, finding 6 |
| M17 drop `doc.setdefault("units", [])` | A4, A5 | Yes | real, finding 7 |
| M18 invalid top ledger no longer refused | A1 | No | caught |
| M19 note date `[:10]` to `[:7]` | A5 | No | caught |
| M20 `--me` not stripped | A2 | Yes | real, finding 9 |
| M21 named select takes the top ledger | A1 | No | caught |

15 caught, 1 equivalent survivor, 5 real survivors. The frontmatter `mutation_score: 71` is 15 caught of 21
applied, comparable only to a rerun of this same sample.

## Traceability

| Criterion | Tests | End to end |
|---|---|---|
| FR-001 argument `resume` | none (SKILL.md prose) | No |
| FR-002 rank by `last_tick`, ties, invalid top | A1: ledger.test lines 23-60 | Yes (`bot-ledger.sh select`) |
| FR-003 named ledger, unknown name | A1: lines 31-39 | Yes |
| FR-004 no ledger refuses | A1: lines 70-73 | Yes |
| FR-005 validate before anything | A1: lines 52-60 | Yes (as `select`, not as the skill) |
| FR-006 never reorder, rows kept | A4: lines 138-140, 154 | Yes for the script; the skill's own rule is prose |
| FR-007 one neighbourhood, one list_sessions, one list_worktrees | none | No |
| FR-008 no input to healthy running child | none | No |
| FR-009 restart counted from events | A3: lines 125-130 | Partly (helper only, not the recovery rule) |
| FR-010 asking row shown again | none | No |
| FR-011 reset continues at step 3 | none | No |
| FR-012 cleanup and queue after reconcile | none (queue suite covers `queue.sh pop` only) | No |
| FR-013 heartbeat and stop condition | none | No |
| FR-014 status block then `last_tick` | U2, A5 `tick`: lines 150-154 | Partly (status render and tick, not the order) |
| FR-015 depth limit lowered, note | A5 note text only: line 149 | Partly (note is stored; the lowering is prose) |
| FR-016 SKILL.md points to resume | none | No |
| FR-017 depth above 0, worktree absent, other project | none | No |
| FR-018 owner rule | U1, A2: schema test 81-84, ledger.test 75-98 | Yes for the script; SKILL.md call site is prose |
| SC-003 file unchanged except by rules | A4 lines 138-140 | Partly |
| SC-004 refusals change no file | `snapshot` and `refused_same`: lines 39, 60, 87, 122 | Yes |
| SC-001, SC-002, SC-005 | none | No |

Untested criteria: FR-001, 007, 008, 010, 011, 012, 013, 016, 017, SC-001, SC-002, SC-005. Tests tracing to nothing:
none (every test traces to FR-002..006, 009, 014, 015, 018 or SC-003/004). Every `traces` entry points at a test that
exists and runs.

## What was not audited

- Skill prose behavior: `resume.md` and `SKILL.md` were not executed. They need a live coordinator session, live
  children and the daemon tools (`neighbourhood`, `list_sessions`, `list_worktrees`); quickstart B4, B5, B6, B7c and B9
  were not run by the unit and not by this audit.
- `scripts/autopilot/queue.py` and `scripts/autopilot/bot-ledger.sh` were read but not mutated; `autopilot-queue.test.sh`
  was graded only for how the feature changed its meaning (finding 1), not smell by smell.
- Coverage: the profile's `coverage` command is Rust and daemon-scoped; no shell or Python coverage tool exists, so
  coverage corroboration is unavailable.
- Mutation was a 21-mutant sample of one file, not a tool run. Performance beyond suite wall time was not assessed.
- CI-only suites and the Rust workspace were not run; the profile's cargo commands do not apply to this feature.
- The pre-squash red outputs in the cycle log are self-reported; the stub the red ran against is not in git history,
  so the red itself could not be reproduced, only the same-commit ordering.
