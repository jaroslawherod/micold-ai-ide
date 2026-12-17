# Quickstart: validating premerge-check

Prerequisites: `git`, `jq`, `python3`, bash; `gh` only for §C. Run from the worktree root.

## A. Suites (the changed scripts only)

```bash
scripts/tests/verdict-guard.test.sh     # guard output unchanged; wait-merge logs under .autopilot/logs
scripts/tests/premerge-check.test.sh    # every slug, parity with the guard, ledger-repair
```

Expected: both end with their pass summary and exit 0. Whole-workspace tests are not needed.

## B. By hand on a fixture

Any case of `premerge-check.test.sh` can be replayed: it prints the clone and fixture directory on
failure. Expected for the main cases (contract: [contracts/premerge-check.md](contracts/premerge-check.md)):

| Fixture | Command | Last line | Exit |
|---|---|---|---|
| approved verdict at the PR head | `GH_FIXTURES=<fx> PATH=<stub>:$PATH scripts/premerge-check.sh specs/042-x/autopilot.yml 8` | `reason=ok` | 0 |
| no `reviews` row for PR 8 | same | `reason=no-verdict` | 12 |
| verdict for an older head, code changed | same | `reason=verdict-stale` | 16 |
| `worktree_branch` removed | same | `reason=ledger-repairable` | 19 |

After each: `git status --porcelain` is empty and the fixture's `comments.log` does not exist.

## C. Dogfood (FR-013)

On this feature's PR, before arming `wait-merge.sh`:

```bash
scripts/premerge-check.sh specs/2673-premerge-check/autopilot.yml <pr>
```

Expected: `reason=no-verdict` (or `pr-link-missing`) before review B, the merge-task loop dispatches
the review and records it, and the second run prints `reason=ok`; only then is the wait armed. The
ledger's `reviews` shows the round, and the merge ends in `MERGED`, not `VERDICT-REFUSED`.
