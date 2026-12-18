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

## Cycle 3: A1-A5, U2 (T005, T006, T008) premerge-check.sh, one slug per condition

- refactor first (structural, green): `head_of`, `record`, `commit_all`, `move_base`, `comments`
  moved to `scripts/tests/lib/verdict-fixtures.sh`; `new_repo valid` writes a schema-valid ledger.
  `verdict-guard.test.sh: 77 cases, 0 failed`.
- tests: `scripts/tests/premerge-check.test.sh`, 34 cases: each passing and failure slug with its
  exit and last line, `<unit>` as a ledger path and as a worktree directory, detail lines, the
  30 s timed case, the side-effect check after every run (`pc`), and the static case (U2).
- red 1: `bash scripts/tests/premerge-check.test.sh` -> `premerge-check.sh: No such file or
  directory` (exit 127); the static case passed on a missing file, so it now requires the file
  (also in the guard's half).
- red 2 (stub `echo reason=unimplemented; exit 1`): `FAIL ok: the verdict's head is the PR head:
  exit 1 (want 0)` ... `premerge-check.test.sh: 34 cases, 32 failed` (the timed case and the
  no-copy grep pass on the stub).
- green: `scripts/premerge-check.sh` per plan D2 -> `34 cases, 1 failed` (the header named
  `gh pr view`), header reworded -> `premerge-check.test.sh: 34 cases, 0 failed` (14 s);
  `verdict-guard.test.sh: 77 cases, 0 failed`.
- refactor: none beyond the fixture move above.

## Cycle 4: A6 (T007) parity of the check and the guard

- tests: 12 `parity: <fixture>` cases in `scripts/tests/premerge-check.test.sh` (`agree`: the check
  exits 0 iff the guard prints ALLOWED, CARRIED or UNGUARDED); exclusions named in the file.
- first run: passes (`46 cases, 0 failed`). Deliberate mutant: `verdict-stale) code=0` in
  `premerge-check.sh` -> `FAIL parity: verdict-stale ... disagree: check exit 0, guard refused`
  (`46 cases, 3 failed`); restored from a copy.
- green: `premerge-check.test.sh: 46 cases, 0 failed`.
- refactor: none.

## Cycle 5: R1-R4 (T009, T010, T011) ledger-repair.sh and the schema.py writers

- fixture (structural): the `gh` stub of `scripts/tests/lib/verdict-fixtures.sh` answers
  `gh pr list --head <b>` from the OPEN `pr-<n>.json` files.
- tests: 21 `repair:` cases in `scripts/tests/premerge-check.test.sh` (`rp` reports `after: file
  changed|unchanged, reviews kept|edited`): worktree_branch set, milestone link, design link, each
  followed by the check passing; nothing missing, two candidates, another open PR in the ledger and
  on the branch, a detached head (exit 3, unchanged); an invalid result restored (exit 4).
- red: `bash scripts/tests/premerge-check.test.sh` -> `ledger-repair.sh: No such file or
  directory` (exit 127), `premerge-check.test.sh: 67 cases, 16 failed`.
- green: `schema.py set` and `schema.py link-pr` (T010), `scripts/autopilot/ledger-repair.sh` per
  plan D3 (T011) -> `premerge-check.test.sh: 67 cases, 0 failed`.
- deliberate mutants (another-PR check off, restore without copy, `-ge 1` candidates) ->
  `67 cases, 4 failed`; restored.
- refactor: none.

## Cycle 6: L1 (T012, T013) wait-merge.sh logs under the worktree

- tests: 2 cases in `scripts/tests/verdict-guard.test.sh`: a red `ci complete` with
  `AUTOPILOT_LOG_DIR` unset prints `RED 8 7 <clone>/.autopilot/logs/pr-8-failed.log`, and the file
  exists.
- red: `bash scripts/tests/verdict-guard.test.sh` -> `RED 8 7 /tmp/pr-8-failed.log`,
  `verdict-guard.test.sh: 79 cases, 2 failed`.
- green: `wait-merge.sh` defaults `logdir` to `<toplevel>/.autopilot/logs` (`${TMPDIR:-/tmp}`
  outside a work tree) and creates it, plan D5 -> `verdict-guard.test.sh: 79 cases, 0 failed`.
- refactor: none.

## Review A fix (M2): the PR link targets only a reviewed scope

- tests: 2 cases in `scripts/tests/premerge-check.test.sh`: M1 reviewed but `running`, an
  unreviewed M2 in `ci` with no `pr`; the repair is `not derivable` and the file is unchanged.
- red: `bash scripts/tests/premerge-check.test.sh` -> `69 cases, 2 failed` (exit 0: it linked M2).
- green: `ledger-repair.sh` keys the milestone candidates on the `vl_unlinked` scopes ->
  `premerge-check.test.sh: 69 cases, 0 failed`.
- refactor: none.
