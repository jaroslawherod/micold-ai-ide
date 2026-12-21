# Review M2 round 2 (A and B combined re-review; model: sonnet)

You are a speckit-autopilot reviewer. You did not write what you review. Do not edit any file.
For code, `grep -n` then `Read` with `offset`/`limit`. Put independent reads in one message.

Contract:
```
VERDICT: CLEAN | CHANGES
F1 [BLOCKER|MAJOR|MINOR] <file>:<line or section> — <what is wrong>
   Evidence: <one line>
   Fix: <concrete change>
```
`CHANGES` only with a BLOCKER or MAJOR. At most 8 findings, at most 3 MINOR.

## Scope

Re-review of the fix diff only, for feature 2657-local-stack-prod-chart, PR #2662, branch
claude/project-thread-gmg0fp: `git diff 15169b6b9 0155cbfb39762c7442abc87dc9e74d303fc5c09e`
(snapshot of round 1: 5f335d4ca2f2af106352732f0ab8446e444a86a0:53be6fb62ad3f21b0390dd58307bdff7f531f50f;
`scripts/autopilot/review-snapshot.sh diff <that snapshot>`). Do not reopen what round 1 passed.
Brief: `scripts/autopilot/brief.py milestone specs/2657-local-stack-prod-chart M2`.

## Round 1 findings and their disposition

Review A (`review-a-M2-findings.md`):
- F1 MAJOR fixed: `migrate_on_exit` rewrites migration/state to `dumped` (atomic tmp+mv) after it
  deletes the cluster when the recorded phase is `restored` or later. Shell suite: the failed
  verification case now expects `dumped`, plus a rerun case expecting jobs `mig-restore mig-digest`
  and `verified`. E2E M8 lists case: asserts `dumped`, restores expected.json, reruns with
  `new_up` and expects `verified` and a fresh `migration: restored`.
- F2 MAJOR fixed: the copy Job tests every non-symlink path for the owner read bit
  (`find "$src" ! -type l ! -perm -u=r`), printing `UNREADABLE <path>` per file, since root reads
  through modes. Static template case added; E2E M8 asserts `UNREADABLE .*e2e-unreadable` in the log.
- F3, F4 MINOR: declined/deferred (ledger `declined`).

Review B (`review-b-M2-findings.md`):
- F1 MAJOR fixed: ledger `tasks:` rows T020-T027 with gates run/excluded; `tdd/cycle-log.md`.
- F2 MAJOR fixed: `drift-M2.md`.
- F3, F4 MINOR: declined (ledger `declined`).

## Check

Confirm each fix holds (especially: does a legitimate old directory ever have a file or dir
without u+r, e.g. Postgres or daemon files, so the new check would reject a good carry-over?
does the rollback leave a rerun that skips copy and dump but restores from `dump.sql`?), each
declined reason stands, and apply the rubric to the fix diff. Review B re-runs **Verify**:
`bash -n` the touched scripts, `node --test scripts/tests/local-stack-verify.test.mjs`,
`bash scripts/tests/e2e-inventory.test.sh`; the migrate shell suite cannot run where `rm` is an
rm-guard shim (say so if so).
