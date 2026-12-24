# Task: before arming the wait, premerge-check

When: [merge.md](merge.md), before `wait-merge.sh` is armed on a PR of this run.

Never arm `wait-merge.sh` on a failing check. Run `scripts/autopilot/premerge-check.sh <ledger> <n>` (read
only; its last line is `reason=<slug>`, slugs and exit codes in its header). On `ok`, `carried` or
`unguarded`, arm the wait of [merge.md](merge.md). Otherwise act on the slug, commit and push the ledger (a
fast-forward), and run the check again:

| Slug | Action |
|---|---|
| `no-verdict`, `verdict-stale`, `head-invalid`, `head-unreachable` | A fresh reviewer on the current head ([review.md](review.md); the fix diff since the reviewed head when there is one), then `record-verdict.sh` for that head |
| `ledger-repairable`, `pr-link-missing` | `scripts/autopilot/ledger-repair.sh <ledger> <n>`; exit 0 (it revalidated the ledger): commit; exit 3 or 4: `blocked` |
| `verdict-not-approved` | The fix loop of [review-rounds.md](review-rounds.md), its round limit included; a `CHANGES` from the loop's own re-review is not a pass |
| `gh-failed` | `gh auth status`, then the check once more; a second `gh-failed` is `blocked` (infra, never a re-review) |
| `ledger-unreadable`, `heads-incomparable`, `ledger-invalid`, `ledger-mismatch`, `usage` | `blocked` |

A push rejected as not a fast-forward: `git merge origin/<branch>`, push, run the check again; it
counts as an attempt. **Bound:** after 3 checks that do not pass, or at a `blocked` slug, stop: do
not arm the wait. Write a `blocked` message (`blocker: premerge-check reason=<last slug>`, `tried`:
the actions taken), check it with `scripts/autopilot/schema.sh validate blocked <file>`, and send
it to the parent (an unsupervised run, with no parent, escalates: category 5).
