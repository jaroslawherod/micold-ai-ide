# Task: tokens and wall time (every unit, every flow)

When: a phase ends, before the commit that finishes the step and before any return.

**Nobody writes the rows by hand (#2724).** Set the ledger's `phase` first, then run `checkpoint.sh`,
then commit: when the phase moved on, it appends the finished phase's `work` row to `phase_times` and
the sessions' new `tokens` rows, prints `RECORDED <phase> …`, and never rewrites earlier rows.
`handoff-check.sh --close` does the same for the last phase of a ledger that git does not track (bug, chore).
`TOKENS none: …` means there are no transcripts (a cloud thread): copy the harness's totals into one
`tokens` row. Then print the two lines of the return and the `done` message with
`scripts/autopilot/autopilot-tokens.py --done-line <ledger>` and `scripts/autopilot/time-report.sh --done-line
<ledger>`; the bug and chore ledgers are not committed, so the lines are what survives.

The ledger holds the rows in its `tokens` list (`schema:ledger`: `model_name`, `effort_level`,
`cache_read`, `cache_write`, `wall_s`, `tool_calls`, `rebuilds`). `token-report.sh` and `--done-line`
read it.

**Wall time** (#2558): a `phase_times` row has `phase`, `kind` (`work`, `ci`, `review`, `queue`,
`blocked` or `owner`), `started_at`, `ended_at` and `wall_seconds`. To tell a wait apart, add its row
before the phase ends: a PR's CI wait is one `ci` row, merge watcher start to merge, with
`queued_seconds` (how long its first check sat queued). The `work` row then leaves those seconds out. `scripts/autopilot/time-report.sh` sums them per phase, kind
and flow and names the three largest sinks; `time-report.sh --done-line <ledger>` prints the `Wall:`
line for the done message's `wall` field. Both reports skip a ledger they cannot read, with a warning. Measurement only: nothing gates on it.

Next: the step that sent you here.
