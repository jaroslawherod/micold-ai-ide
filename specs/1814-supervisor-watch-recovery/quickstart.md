# Quickstart: supervisor watch loop and recovery (#1814)

Prerequisites: bash, `jq`, a checkout with this feature built. No `gh`, no MCP, no live session.

## A. Fixture run (the whole loop, no sessions)

```bash
scripts/tests/supervisor-recover.test.sh        # classifier, ladder, record, escalation, skill grep cases
scripts/tests/supervisor.test.sh                # the existing suite still passes
```

Expected: every case `ok`, exit 0. By hand, one run:

```bash
cd "$(mktemp -d)" && L=sup.md
S=<repo>/scripts/autopilot/supervisor.sh
echo '{"state":"running","since":1000}' > rs.json
echo '[{"ref":"s2","lifecycle":"running","activity":"working"}]' > ses.json   # s1 is absent: dead
$S recover classify --run rs.json --sessions ses.json --session s1 --branch b1 --now 5000 --ledger $L
# restart dead
$S recover record b1 5000 restart --ledger $L
```

See [contracts/recover-cli.md](contracts/recover-cli.md) for the arguments and
[data-model.md](data-model.md) for the decision table.

## B. Success criteria in the fixture

| SC | Fixture | Expected |
|---|---|---|
| SC-001 | `running` run, session absent | `restart dead`, one row, new Session cell |
| SC-002 | `stuck` run, three wakes one dwell limit apart | `nudge`, `interrupt-resume`, `escalate`, then `none escalated`: 1, 1, 1 |
| SC-003 | N healthy runs, 50 wakes | 0 `record` calls, 0 sends |
| SC-004 | any scripted sequence | rows in *Interventions* equal the actions |
| SC-005 | rows whose `parent` is another ref, none or `removed` | never classified by the skill; `classify --me` prints `none foreign` |
| SC-006 | live run, `context_tokens` 200000, cap 150000 | `clear-resume over-cap`, never `restart` |

## C. Skill walk-through (by hand, fake MCP)

With a fake `list_sessions` that omits a session of a `running` row and a fake `create_session`, follow
SKILL.md *Recover* step by step: the order is ownership check, read, classify, re-read, record,
effect. A failing fake `create_session` must leave the row and a Note, and the next wake must take the
next rung, not repeat the call.

**Result (close, 2026-12-04, by hand against SKILL.md *Recover* and the `supervisor.sh recover` CLI, fake sessions list):** the steps run in the order Own, Read, Classify, Re-read, Record, Effect (steps 1-6). A `running` row whose session is absent from the list classifies `restart dead`; after `recover record ... restart` and a failed create (Note `create_session failed`, Session unchanged) the next wake classifies `restart dead` again (the next death rung), and after the cap of two restart rows `escalate dead-cap`, which is not repeated. A failing effect therefore never repeats on the same wake and the next wake takes the next rung. The skill's failure step is prose; its effects are not exercised by a real session (cloud, no MCP).
