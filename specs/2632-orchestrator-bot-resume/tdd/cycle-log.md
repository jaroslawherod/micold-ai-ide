# Cycle Log: 2632-orchestrator-bot-resume, M1 (#2632)

Append only. Newest last.

## Baseline

- suite: not run in full (autopilot unit rules: changed suites only, CI runs the rest).
  At 567d280cd: `autopilot-schema` 252 ok, `autopilot-schema-drift` 13 ok, `autopilot-bot-status`
  9 ok, `autopilot-queue` 33 ok, 0 failed.

## Cycle 1: U1, U2 (T000, T001) optional `owner` in the bot ledger

- tests: `scripts/tests/autopilot-schema.test.sh` "bot-ledger: owner validates", "bot-ledger: a
  non-string owner is refused"; `scripts/tests/autopilot-bot-status.test.sh` "owner field validates
  in the fixture", "owner leaves the status unchanged".
- red: `bash scripts/tests/autopilot-schema.test.sh` -> `FAIL bot-ledger: owner validates: want
  [valid bot-ledger] got [invalid document: empty document]` (`invalid owner: not a field of
  bot-ledger`); `bash scripts/tests/autopilot-bot-status.test.sh` -> `FAIL owner field validates in
  the fixture: want [valid bot-ledger] got [invalid owner: unknown field]`.
  "a non-string owner is refused" passed on the first run for the wrong reason (unknown field);
  after the field exists it fails for the type: `invalid owner: expected a non-empty string`.
- green: `owner: {type: string, required: false}` in `schemas/bot-ledger.yml`;
  `schema.sh drift --fix` added the line to `.claude/skills/coordinator/formats.md` (the skill was
  renamed from orchestrator-bot on main, decision D2). Suites: schema 254 ok, bot-status 11 ok,
  schema-drift 13 ok, 0 failed.
- refactor: none needed.

## Cycle 2: B1 (T002) ledger lock and atomic write move to `bot_ledger.py`

- structural move, no behavior: `Refused`, `ledger_path`, `write` and the lock-parse-validate-apply
  block of `queue.py` `main` moved to new `scripts/autopilot/bot_ledger.py` (`locked_update(path,
  fn)`); `queue.py` imports them and keeps no copy.
- green: `bash scripts/tests/autopilot-queue.test.sh` -> 33 ok, 0 failed (unchanged suite).
- refactor: none beyond the move.

## Cycle 3: A1, A2 (T003, T004) `select` and `owner`

- tests: new `scripts/tests/autopilot-bot-ledger.test.sh`, 27 cases (select: one ledger, latest
  wins, named, unknown name refused and listed, no file changed, tie by mtime, empty and unparsable
  `last_tick` last, invalid top refused without fallback and listed others, invalid lower listed, no
  directory, empty directory; owner: FREE records me, OWN, HELD exit 1 file identical, dead owner
  replaced, `--me` missing or empty exit 2, missing ledger refused).
- red: `bash scripts/tests/autopilot-bot-ledger.test.sh` against a `bot-ledger.sh` wrapper and a
  `main` that only prints usage -> `FAIL one ledger is selected: want [selected	bot-a
  2026-12-17T10:00:00Z] got []`, 22 of 27 failed.
- green: `cmd_select` (`survey`, `ranked`, `other_line`) and `cmd_owner` in `bot_ledger.py`.
  First green run had 2 failures from test mistakes, fixed in the test before any code change:
  "empty and unparsable last_tick rank last" assumed an order between two untimed ledgers whose
  mtimes were not set (both rank last, the contract orders them by mtime: the test now sets it);
  "an invalid lower ledger is listed as invalid" cut by character count across tabs (now cuts by
  field). Then the snapshot helper compared the parent directory's mtime, which other cases change
  (now it lists only the ledger files). Suite: 27 ok, 0 failed; `autopilot-queue` 33 ok.
- refactor: none needed.

## Cycle 4: A3, A4, A5 (T005, T006) `restarts`, `row`, `event`, `note`, `tick`

- tests: `scripts/tests/autopilot-bot-ledger.test.sh`, 31 new cases: restarts counts only the unit's
  `restart` events; event appends (`--at` default now UTC, `--pr` a number, unknown event refused,
  file identical); row sets fields, keeps unit order and queue numbers, refuses an unknown unit,
  `unit`, `queue`, an invalid enum value and an unknown field (each file identical), no field is
  usage; note appends today's dated note (the FR-015 limit text); tick sets and defaults
  `last_tick` and makes the ledger rank first; six concurrent event and note writers lose nothing,
  no temp file left.
- red: `bash scripts/tests/autopilot-bot-ledger.test.sh` -> `FAIL restarts with no events: want [0]
  got []`, 18 of 58 failed (the "changes no file" halves passed trivially on the stub).
- green: `cmd_restarts`, `cmd_row`, `cmd_event`, `cmd_note`, `cmd_tick` and `update` (every write
  through `locked_update`, so it validates before writing). Suite 58 ok, 0 failed;
  `autopilot-queue` 33 ok.
- refactor: none needed.

## Cycle 5: review-fix round `12eaf147b` (T015, recorded after the fact)

The round changed tests and source in one commit (TEST_AFTER). The red below is the post-fix suite
(`git show 12eaf147b:scripts/tests/autopilot-bot-ledger.test.sh`) run against the pre-fix source
(`git show 12eaf147b^:scripts/autopilot/bot_ledger.py` copied over `bot_ledger.py`, restored with
`git checkout --`, no stash).

- red: 59 ok, 6 FAIL, plus a `Traceback ... IsADirectoryError` on a directory ledger.
  - `FAIL a non-UTF-8 file and a directory are listed, select still works: want [3|selected	bot-good] got [0|]`
  - `FAIL --live-sessions missing is a usage error, owner kept: want [2:s3] got [0:s4]`
  - `FAIL an event of an unknown unit is refused` and `... changes no file`
  - `FAIL an unknown event is refused` (no unit check, event index differs)
  - `FAIL text and string fields stay as given`
  - "a bad number is refused" passed pre-fix; it guards the typed-row change but did not go red.
- green: same test file against the fixed source: 65 ok, 0 failed.

## Cycle 6: remediation of `tdd/verification.md` (T011, T012, T014, T016, T017)

Each proof applies one mutant to `scripts/autopilot/bot_ledger.py`, runs the suite, then `git checkout --` the file.

- T011 (finding 1): `autopilot-queue.test.sh` now counts `^\.ledger-`. Mutant: `write()` leaves
  `.ledger-leak.tmp` after `os.replace`. red: `FAIL no temp file is left: want [0] got [1]`. Green unmutated: 33 ok.
- T012 M14 (drop `os.chmod`): red `FAIL a write keeps the ledger's file mode: want [640] got [600]`.
- T012 M15 (drop temp cleanup): red `FAIL a failed write leaves no temp file: want [0] got [1]`. The failure is a
  write over the size limit (`ulimit -f 1` in a subshell, ledger over 1 KiB).
- T016 M16 (`--pr` not stripped of `#`): red `FAIL event --pr '#78' stores 78: want [78] got [77]`.
- T016 M17 (drop `setdefault("units", [])`): red `FAIL row on a ledger with no units key refuses the unit` and the
  same for `event`. The contract states no result for a ledger without `units`; the cases assert the current
  behavior (`refused: no unit u1`, exit 1).
- T016 M20 (`--me` not stripped): red `FAIL --me is stripped: a padded id is recorded bare`.
- T014: `autopilot-coordinator-resume-doc.test.sh` run with `SKILL_DIR` on a copy with the hint removed and
  `bot-ledger.sh restarts` renamed `rewind`: red on the argument hint and `want [] got [rewind]`.
- T017: joined `ok` lines split, `events[3]` replaced by the computed index, note date checked against the UTC
  date before and after the call.
- final: `autopilot-bot-ledger` 83 ok, 0 failed; `autopilot-queue` 33 ok.

