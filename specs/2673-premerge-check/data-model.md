# Data model: premerge-check

No new persistent entity. The feature reads and, in the repair only, writes fields of the existing
ledger (`schema:ledger`, `.claude/skills/speckit-autopilot/schemas/ledger.yml`).

## Ledger fields read

| Field | Read by | Use |
|---|---|---|
| `worktree_branch` | `vl_find_ledger`, check step 4 | which ledger the guard picks; `ledger-mismatch` |
| `prs[].pr`, `prs[].purpose`, `prs[].state` | `vl_scopes`, `vl_unlinked`, repair | `design` scope; the only-open-PR rule |
| `milestones[].id`, `.pr`, `.state` | `vl_scopes`, `vl_unlinked`, repair | milestone scope; the one-candidate rule |
| `reviews[].review`, `.round`, `.scope`, `.head`, `.verdict` | `vl_required`, `vl_evaluate` | the decision |

## Fields the repair may write (FR-008)

| Field | Value | Precondition | Validation after |
|---|---|---|---|
| `worktree_branch` | `git branch --show-current` in the ledger's worktree | missing or empty; current branch not empty | `schema.sh validate ledger` |
| `milestones[<i>].pr` | `<pr>` | `<pr>` is the branch's only open PR; no active ledger entry names another PR; exactly one milestone in `open`, `in-review` or `ci` without `pr` | same |
| new `prs[]` entry `{pr: <pr>, purpose: design, state: open}` | `<pr>` | same PR rule; no `prs[]` entry of purpose `design`; a `reviews` row with scope `design` exists; no milestone candidate | same |

Exactly one candidate across both rows, else `not derivable`. A `design` entry without `pr` is
schema-invalid and is not repaired (`ledger-invalid`).

Never written: anything under `reviews`, a verdict, a head. A failed validation restores the file.

## Reason slug

One token per outcome, each paired with one exit code: the table in
[contracts/premerge-check.md](contracts/premerge-check.md). Passing: `ok`, `carried`,
`unguarded`. Library-internal and guard-only: `carry-failed` (C10), never printed by the check.

## Repair attempt (merge task)

| State | Next |
|---|---|
| check passes | arm `wait-merge.sh` |
| check fails, slug has an action, attempts < 3 | act, commit, push fast-forward, attempts + 1, check again |
| push rejected | merge `origin/<branch>`, attempts + 1, check again |
| slug without action, or attempts = 3 | `blocked` to the parent; the wait is not armed |

`gh-failed` gets one retry after `gh auth status`; a second `gh-failed` is `blocked`.
