# Cycle Log: 2673-premerge-check, M1 (#2673)

Append only. Newest last.

## Baseline

- suite: not run in full (autopilot unit rules: changed suites only, CI runs the rest).
  `bash scripts/tests/verdict-guard.test.sh` -> `verdict-guard.test.sh: 71 cases, 0 failed` at ceb31570c.

## Cycle 1: B1 (T001) the verdict fixtures move into a shared lib

- structural move, no behavior: `gh` stub, `new_repo`, `write_ledger`, `pr_json` moved from
  `scripts/tests/verdict-guard.test.sh` to `scripts/tests/lib/verdict-fixtures.sh` (it sources
  `autopilot-fixtures.sh`).
- green: `bash scripts/tests/verdict-guard.test.sh` -> `verdict-guard.test.sh: 71 cases, 0 failed`.
- commit: 287a05273.

## Cycle 2: B2 (T002) characterization of a carry over two rows on one head; U1 (T002-T004) the guard keeps no copy of the rules

- tests: `scripts/tests/verdict-guard.test.sh` "carry: two rows on one head are carried", "... read
  the comments once", "... post one comment", "carry: a carry failure names the review and round"
  (B2); "guard keeps no copy of the verdict rules", "guard reads the PR head through vl_read_pr" (U1).
  The `gh` stub logs `--json comments` reads to `comment-reads.log`.
- B2 first run: passes against the current guard (characterization, BASELINE). Deliberate mutant:
  dedupe line removed and the round prefix dropped in `verdict-guard.sh` ->
  `FAIL carry: two rows on one head read the comments once` and
  `FAIL carry: a carry failure names the review and round`; guard restored from a copy.
- U1 red: `bash scripts/tests/verdict-guard.test.sh` -> `FAIL guard keeps no copy of the verdict
  rules: exit 1 (want 0)`, `FAIL guard reads the PR head through vl_read_pr: exit 1 (want 0)`,
  `77 cases, 2 failed`.
- green (T003, T004): `vl_read_pr`, `vl_unlinked`, `vl_evaluate` (callback, `VL_SLUG`/`VL_WHY`/
  `VL_REVIEWED`/`VL_CARRIED`) and `VL_LEDGER_REL` in `verdict-lib.sh`; the guard calls them, with
  `vg_post_carry` as its carry callback -> `verdict-guard.test.sh: 77 cases, 0 failed`, no assertion edited.
- refactor: none.
