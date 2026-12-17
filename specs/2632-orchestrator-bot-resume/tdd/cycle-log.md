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
