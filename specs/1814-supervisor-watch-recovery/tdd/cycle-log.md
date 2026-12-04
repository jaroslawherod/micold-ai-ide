# TDD cycle log, M1 (recorded at close)

Replayed in the close unit: `scripts/tests/supervisor-recover.test.sh` as committed in the test commit 8aeeb0188 (before the source commit c31aa13e0). Red: 73 cases, 73 failures (no `recover` subcommand). Green: c31aa13e0.

# TDD cycle log, M2

Cloud run, shell tests only. Red replayed at close: the test file of 088525a5c against the M1 source (c31aa13e0): 119 cases, 34 failures (the M2 rows, ladder, record and escalation cases). The failing cases (T009-T012) and the implementation (T013-T016) landed in one commit (088525a5c), so no separate red commit exists; red-before-green is not evidenced by git history. Green: `bash scripts/tests/supervisor-recover.test.sh` (all cases pass). Review fixes: branch validation also rejects control characters.

# TDD cycle log, M3

Cloud run, shell tests only.

- Red: commit 33dfaa6ef adds the T017 skill grep cases, the T018 split of "skill does not unblock or restart a reported run", and the T019 multi-wake fixture. `bash scripts/tests/supervisor-recover.test.sh`: 152 cases, 21 failures (every skill case: no *Recover* section, old Restart step 4, old Report sentence, old Watcher text). `bash scripts/tests/supervisor.test.sh`: 293 cases, 2 failures (the two new T018 cases). The T019 fixture cases passed at once: they drive the M2 classifier, which already answered every rule; they pin the skill's order (classify, re-read, record, effect) and SC-001..SC-006.
- Green: T020/T021 write *Recover* and edit *Restart* step 4, *Report* and *Watcher* in `.claude/skills/autopilot-supervisor/SKILL.md`; one test fix (a case's output regex `failure` against the line's `Failure`). Both suites: 0 failures; `supervisor-ownership`, `agent-tools-parent-docs`, `documentation-set`, `autopilot` test scripts pass.
- Quickstart A hand example: `restart dead`, then the row `| b1 | 5000 | restart |`.
