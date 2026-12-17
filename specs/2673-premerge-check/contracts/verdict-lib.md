# Contract: `scripts/autopilot/verdict-lib.sh` additions

Existing functions keep their signatures and behavior. Additions:

```
vl_evaluate <pr> <P> <branch> <base> <ledger> [<on-carry>]
```

The decision of every required review row for head `<P>` (the former loop of `verdict-guard.sh`).
Fetches the branch once when `<P>` is missing locally, and the base when a carry is tried.

| Return | `VL_SLUG` | Other variables |
|---|---|---|
| 0 | `ok` | none |
| 0 | `carried` | `VL_CARRIED`: the carried reviewed heads, space-separated, in row order |
| 1 | `no-verdict`, `verdict-not-approved`, `head-invalid`, `head-unreachable`, `verdict-stale`, `heads-incomparable`, `carry-failed` | `VL_WHY`: the guard's `re-review:` text; `VL_REVIEWED`: the reviewed head or empty |

`<on-carry>` is a function name called as `<on-carry> <H> <P>` when a row carries and `H` is not
yet in `VL_CARRIED` (the dedupe runs first, as at verdict-guard.sh line 56); a non-zero return
with `VL_WHY` set makes the row fail with `carry-failed`, and `vl_evaluate` prefixes the reason
with `<review> round <n>: ` as the guard does today. Omitted: the carry succeeds with no side
effect. The guard passes a callback holding today's comment read and post.

```
vl_read_pr <pr>
```

`gh pr view` for head, branch and base (base defaults to `main`). Sets `VL_P`, `VL_BRANCH`,
`VL_BASE`. Returns 0; 1 when `gh` fails (guard text `PR head unreadable (gh failed)`); 2 when the
head is not 40-hex or the branch is empty (`PR head unreadable`, `VL_P` cleared).

```
vl_unlinked <ledger>
```

Prints, one per line, each `reviews[].scope` that is a `milestones[].id` whose entry has no `pr`,
or `design` when no `prs[]` entry has purpose `design` with a `pr`. Empty when none.

```
vl_find_ledger <branch>       (existing) also sets VL_LEDGER_REL, the repository-relative path
```

`verdict-guard.sh` after the change: calls `vl_read_pr`, `vl_find_ledger`, then
`vl_evaluate "$pr" "$P" "$branch" "$base" "$ledger" vg_post_carry`, and prints
`VERDICT-REFUSED $pr reviewed ${VL_REVIEWED:-none} current $P re-review: $VL_WHY` (exit 7),
`CARRIED $pr <last of VL_CARRIED> $P` or `ALLOWED $pr $P`, the same lines as today.
