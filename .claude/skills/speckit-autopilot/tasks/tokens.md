# Task: record the tokens (every unit, every flow)

When: a phase ends, before the commit that finishes the step and before any return.

Run `scripts/autopilot-tokens.py --ledger <ledger> --phase <unit> --effort <effort>
--worktree`: it appends the `## Tokens` rows and never rewrites earlier ones, so a run that dies
keeps its numbers. It needs no `gh` or `mise`. Without the transcripts (a cloud thread), copy the
harness's totals into one `Tokens` row by hand. Then print the DONE line with
`scripts/autopilot-tokens.py --done-line <ledger>`; the bug and chore ledgers are not committed, so
the line is what survives.

A YAML ledger holds the rows in its `tokens` list (`schema:ledger`: `model_name`, `effort_level`,
`cache_read`, `cache_write`, `wall_s`, `tool_calls`, `rebuilds`). `token-report.sh` and `--done-line`
read it; `--ledger` does not append to one yet, so copy the rows into `tokens` by hand.

**Wall time** (#2558, YAML ledger): at the same phase end append one `phase_times` row (`phase`,
`kind` = `work`, `ci`, `review`, `queue`, `blocked` or `owner`, `started_at`, `ended_at`,
`wall_seconds`). A PR's CI wait is one `ci` row, merge watcher start to merge, with `queued_seconds`
(how long its first check sat queued). `scripts/autopilot/time-report.sh` sums them per phase, kind
and flow and names the three largest sinks; `time-report.sh --done-line <ledger>` prints the `Wall:`
line for the done message's `wall` field. Measurement only: nothing gates on it.

Next: the step that sent you here.
