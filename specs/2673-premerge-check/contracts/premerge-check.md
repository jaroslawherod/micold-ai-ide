# Contract: `scripts/premerge-check.sh` and `scripts/autopilot/ledger-repair.sh`

## premerge-check.sh

```
scripts/premerge-check.sh <unit> <pr>
  <unit>  a ledger path, or a worktree whose ledger ledger-of.sh resolves
  <pr>    the PR number (a leading # is stripped)
```

Run from a clone of the repository. Reads GitHub once (`gh pr view`), may `git fetch` the branch
and base. Writes no file in the repository, posts nothing, pushes nothing (FR-001).

Output: at most one detail line (the guard's `re-review:` text, or `invalid <field>: <why>`), then
exactly one last line `reason=<slug>`. The table is copied into the script header (FR-002).

| Slug | Exit | Condition (spec Background) | Detail line |
|---|---|---|---|
| `ok` | 0 | every required review approved for the head, or for a head differing only in ledger files | none |
| `carried` | 0 | approved verdict over a replay or a conflict-free merge of main (#2725); no comment posted (FR-006) | `carried <H> -> <P>` |
| `unguarded` | 0 | C2: no ledger names the branch and no `<unit>` ledger | none |
| `usage` | 2 | empty or missing argument | usage text |
| `gh-failed` | 10 | C1: `gh pr view` fails, head not 40-hex, or branch empty | `PR head unreadable ...` |
| `ledger-unreadable` | 11 | C3 | `ledger unreadable` |
| `no-verdict` | 12 | C4, and no unlinked verdict (FR-007a) | `no verdict recorded for this PR` |
| `verdict-not-approved` | 13 | C5 | `<review> round <n> is not approved (<verdict>)` |
| `head-invalid` | 14 | C6 | `<review> round <n> has no valid head` |
| `head-unreachable` | 15 | C7, after one fetch | `... reviewed head or current head unreachable` |
| `verdict-stale` | 16 | C8 | `... head changed since the review` / `... has no change` |
| `heads-incomparable` | 17 | C9 | `... heads cannot be compared` / `... base unreadable` |
| `ledger-invalid` | 18 | C12: an invalid field outside the repairable set | first `invalid <field>: <why>` |
| `ledger-repairable` | 19 | the only invalid line is `invalid worktree_branch: missing` | that line |
| `pr-link-missing` | 20 | C4, but a `reviews` scope names a milestone without `pr` or `design` without a `design` entry (FR-007a) | the unlinked scopes |
| `ledger-mismatch` | 21 | the `<unit>` ledger is not the ledger the guard picks for the branch | both paths |

C10 and C11 happen only at merge time and have no slug (FR-003).

A `<unit>` path that does not exist is `usage`. First failure wins, in the order of plan D2.
Parity (SC-002): when both read the same inputs (a schema-valid ledger, `gh` answering, `<unit>`
naming the ledger the guard picks), exit 0 iff `verdict-guard.sh` prints `ALLOWED`, `CARRIED` or
`UNGUARDED`. `ledger-mismatch` is outside it by definition (the inputs differ) and is stricter by
design: never a pass.

## ledger-repair.sh

```
scripts/autopilot/ledger-repair.sh <ledger> <pr>
```

| Last line | Exit | Meaning |
|---|---|---|
| `repaired <field>=<value>` (one per write) | 0 | written and `schema.sh validate ledger` passes |
| `not derivable: <why>` | 3 | nothing to repair, none or several candidates (only scopes `vl_unlinked` reports count), another open PR, detached head; nothing written |
| the `invalid …` lines of `schema.sh validate ledger` | 4 | validation failed; the file is restored |
| usage text | 2 | bad arguments |

It never commits or pushes; the merge task does. Rules: plan D3, [../data-model.md](../data-model.md).

## schema.py subcommands (new)

```
schema.py set <ledger> <top-level-key> <value>     set a top-level scalar (used for worktree_branch)
schema.py link-pr <ledger> <pr> <milestone-id|design>
                                                   set milestones[id=<id>].pr, or append
                                                   {pr, purpose: design, state: open} to prs[]
```

Both write through the same YAML writer as `review-add`; neither touches `reviews`.
