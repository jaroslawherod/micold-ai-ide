# Task: record the tokens (every unit, every flow)

When: a phase ends, before the commit that finishes the step and before any return.

Run `scripts/autopilot-tokens.py --ledger <ledger> --phase <unit> --effort <effort>
--worktree`: it appends the `## Tokens` rows and never rewrites earlier ones, so a run that dies
keeps its numbers. It needs no `gh` or `mise`. Without the transcripts (a cloud thread), copy the
harness's totals into one `Tokens` row by hand. Then print the DONE line with
`scripts/autopilot-tokens.py --done-line <ledger>`; the bug and chore ledgers are not committed, so
the line is what survives.

Next: the step that sent you here.
