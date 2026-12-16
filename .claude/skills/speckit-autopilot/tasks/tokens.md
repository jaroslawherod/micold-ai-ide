# Task: record the tokens (every unit, every flow)

When: a phase ends, before the commit that finishes the step and before any return.

Run `scripts/autopilot-tokens.py --ledger <ledger> --phase <unit> --effort <effort>
--worktree`: it appends the `tokens` rows and never rewrites earlier ones, so a run that dies
keeps its numbers. It needs no `gh` or `mise`. Without the transcripts (a cloud thread), copy the
harness's totals into one `tokens` row by hand. Then print the DONE line with
`scripts/autopilot-tokens.py --done-line <ledger>`; the bug and chore ledgers are not committed, so
the line is what survives.

The ledger holds the rows in its `tokens` list (`schema:ledger`: `model_name`, `effort_level`,
`cache_read`, `cache_write`, `wall_s`, `tool_calls`, `rebuilds`). `token-report.sh` and `--done-line`
read it.

Next: the step that sent you here.
