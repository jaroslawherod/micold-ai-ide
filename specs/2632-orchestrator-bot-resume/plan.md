# Implementation Plan: `/orchestrator-bot resume` continues a bot from its ledger

**Branch**: `feat/2632_feat-skill-orchestrator-bot-resume-continues-a-bot` | **Date**: 2026-12-17 |
**Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2632-orchestrator-bot-resume/spec.md`

## Summary

Add a `resume [<bot-name>]` form to the orchestrator-bot skill. The mechanical parts (choose the
ledger, check and take the `owner`, count restarts, append events and notes, set a row field,
set `last_tick`) go in one new script, `scripts/autopilot/bot-ledger.sh` (stdlib Python
`bot_ledger.py`), every write under the lock and atomic replace `queue.sh` already uses. Those two
helpers move out of `queue.py` into `bot_ledger.py` so both scripts share them. The judgement steps
(health of each row, which existing rule applies) are skill text, in a new file
`.claude/skills/orchestrator-bot/resume.md` that `SKILL.md` links to, so a normal start or tick does
not load them. The `bot-ledger` schema gains an optional `owner` (the bot's session id), and
`formats.md` is regenerated from it.

## Technical Context

**Language/Version**: Python 3 (stdlib only, as `queue.py` and `schema.py`), Bash wrapper; Markdown
skill text.

**Primary Dependencies**: `scripts/autopilot/schema.py` (`parse`, `dump`, `validate`),
`scripts/autopilot/queue.py` (lock and atomic write, moved to `bot_ledger.py`), micold MCP tools
`whoami`, `neighbourhood`, `list_sessions`, `list_worktrees`, `read_session_output`.

**Storage**: the untracked YAML file `.orchestrator/<bot-name>.yml` (`bot-ledger` schema) in the
project root on the daemon's persistent volume. No new storage.

**Testing**: shell test `scripts/tests/autopilot-bot-ledger.test.sh` (new, same style as
`scripts/tests/autopilot-queue.test.sh`); `scripts/tests/autopilot-queue.test.sh` stays green after
the move; `scripts/tests/autopilot-schema-drift.test.sh` and `autopilot-schema.test.sh` cover the
schema change and the regenerated `formats.md`; the skill steps are checked by the agent-run
scenarios of [quickstart.md](quickstart.md).

**Target Platform**: Linux, inside the daemon pod where the bot session runs.

**Project Type**: agent skill plus a helper CLI script.

**Performance Goals**: SC-005: a resume makes at most the tool calls of one heartbeat tick plus the
selection (one `bot-ledger.sh select`, which lists `.orchestrator/` and validates each ledger in
one process), one `whoami` (a fresh session does not know its own session id; see research R3) and
one `bot-ledger.sh owner`.

**Constraints**: no change to Rust code, the daemon or the client; no new MCP tool; refusals change
no file (SC-004); the resume never rebuilds or reorders the ledger (FR-006).

**Scale/Scope**: one to a few ledgers per project, tens of rows per ledger.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS | Every `bot-ledger.sh` command gets a failing case in `autopilot-bot-ledger.test.sh` before its code; the move of the lock and write out of `queue.py` runs under the existing `autopilot-queue.test.sh` first. Skill prose has no executable test: its behaviour is checked by the quickstart scenarios, as for the other orchestrator-bot sections. |
| II. Multi-Session | PASS | The `owner` field is the multi-session guard: a second live session cannot act as the same bot (FR-018). Every write takes the ledger lock, so a child or `queue.sh` writing at the same time loses nothing. Children stay addressed by their own session id only. |
| III. Worktree Integration | PASS | The bot runs from the project root (`default`); resume refuses at depth above 0 (FR-017). It never recreates a missing worktree; ownership stays by worktree `parent` (`runs-of-parent.sh`). |
| IV. Kubernetes Runtime | PASS | Runs inside the existing daemon pod; state stays in the ledger file on its volume; nothing leaves the cluster. |
| V. TS client, Rust core | N/A | No client or Rust change. |
| VI. Linux, browser reach | N/A | Script runs on Linux; no UI. |
| VII. Documentation | PASS | The skill text is the documentation of this developer tool and ships in the same change; `formats.md` is regenerated from the schema and checked by `schema.sh drift` in CI. No user-guide page: the bot is not a product feature. |
| VIII. Reusable UI | N/A | No UI. |

Prose requirements (T014, `tdd/verification.md` finding 2). Mechanical check: FR-001 (`SKILL.md` `resume`
argument hint and link to `resume.md`) and the `bot-ledger.sh` commands `resume.md` names, in
`scripts/tests/autopilot-coordinator-resume-doc.test.sh`. Accepted exemptions, because the behavior is the
coordinator model following `resume.md` against live `neighbourhood`, `list_sessions` and `list_worktrees` calls, which
no script can drive, and each is covered by the quickstart scenario named: FR-007 (read budget, B4), FR-008 (health
classification, B5), FR-010 (message relay, B6), FR-011 (reset and restart, B7c), FR-012 (cleanup and queue, B7c),
FR-013 (status block, B9), FR-016 (wording of the stop messages, B9), FR-017 (depth refusal, B4). SC-002 and SC-005
follow the same exemption. The quickstart results for these are tracked under T013.

Post-design re-check: unchanged, PASS. No violation, so no Complexity Tracking.

## Requirement map

| FR | Where |
|---|---|
| FR-001 | `SKILL.md` frontmatter `argument-hint` gains `resume [<bot-name>]`; a "Resume" line in "Inputs and limits" routes the argument to [resume.md](../../.claude/skills/orchestrator-bot/resume.md) (new). |
| FR-002, FR-003, FR-004 | `bot-ledger.sh select [<bot>]`, [contracts/bot-ledger-cli.md](contracts/bot-ledger-cli.md) *select*. |
| FR-005 | `select` validates every listed ledger and refuses on an invalid selected one (same contract); `resume.md` step 2 stops on a refusal. |
| FR-006 | `resume.md` names the only writes allowed; `bot-ledger.sh` has no command that removes or reorders a row; SC-003 test compares the file before and after. |
| FR-007 | `resume.md` step 3 and 5: one `neighbourhood`, one `list_sessions`, one unfiltered `list_worktrees`, ~12 lines of `read_session_output` per running session. |
| FR-008 | `resume.md` step 5, row class *healthy*: no send. |
| FR-009 | `bot-ledger.sh restarts <bot> <unit>` counts the unit's `restart` events; `resume.md` applies "Wake and recover" with that count. |
| FR-010 | `resume.md` step 5, row class *asking*: `ESC` again from `question` and `recommended`. |
| FR-011 | `resume.md` step 5, row class *reset half done*: "Context reset on request" step 3. |
| FR-012 | `resume.md` step 6: "Cleanup of done units", then "Queue" (`queue.sh pop`). |
| FR-013 | `resume.md` step 7: the "Heartbeat" step-7 stop condition decides heartbeat or "Finish". |
| FR-014 | `resume.md` step 8: `bot-live.sh`, `bot-status.sh` printed unchanged, then `bot-ledger.sh tick`. |
| FR-015 | `resume.md` step 1: limit from the ledger notes, lowered to `neighbourhood.max_depth`; `bot-ledger.sh note`. |
| FR-016 | `SKILL.md` "Ledger" and "Wake and recover" replace "on a restart read the ledger first ..." with a link to `resume.md`. |
| FR-017 | `resume.md` step 1 (depth refusal before any ledger read), step 5 classes *worktree gone* and *unreachable*. |
| FR-018 | Schema field `owner` ([data-model.md](data-model.md)); `bot-ledger.sh owner` ([contract](contracts/bot-ledger-cli.md) *owner*); `resume.md` step 4; `SKILL.md` "Ledger": a start or wake by `/orchestrator-bot <bot-name>` runs `whoami` and the same owner check right after the ledger is created or read, so a normally started bot holds the ledger too. |

## Design

### Resume steps (`resume.md`)

The full command contract is [contracts/resume-command.md](contracts/resume-command.md). In order:

1. **Where am I.** `whoami` (own session id and worktree ref) and `neighbourhood`. Depth above 0:
   refuse, read no ledger.
2. **Which ledger.** `bot-ledger.sh select [<bot>]`. A refusal is printed and the resume ends. On
   success the first output line names the bot (and a broken tie), then the other ledgers.
3. **Live state.** `list_sessions` into `<scratch>/sessions.json`, `list_worktrees` unfiltered into
   `<scratch>/worktrees-all.json`.
4. **Owner.** `bot-ledger.sh owner <bot> --live-sessions "<ids>" --me <own id>`, where `<ids>` are
   the `list_sessions` rows whose status is not `stopped` (the "absent or stopped = dead" rule of
   "Wake and recover"). `HELD`: print the holder, stop, change nothing. `OWN`/`FREE`: the script has
   written `owner`.
5. **Reconcile rows**, one class per row, each applying the existing rule: healthy (no send), dead
   ("Wake and recover", restart count from `bot-ledger.sh restarts`), asking (`ESC` again), reset
   half done ("Context reset on request" step 3), worktree gone (report), other project
   (`unreachable`, untouched), CI-waiting (no send, no slot). The limit check of FR-015 happens here
   too, from step 1's `max_depth`. Ownership before every send: `runs-of-parent.sh --check`.
6. **Cleanup and queue** as one heartbeat tick (steps 3 to 5 of "Heartbeat").
7. **Heartbeat or Finish** by the step-7 stop condition.
8. **Report.** `bot-live.sh`, events recorded, `bot-status.sh` printed unchanged, `bot-ledger.sh
   tick <bot> <now>`.

### Script `scripts/autopilot/bot-ledger.sh`

New. Bash wrapper (`exec python3 -B bot_ledger.py`) as `queue.sh`. Commands: `select`, `owner`,
`restarts`, `row`, `event`, `note`, `tick`; contract and outputs in
[contracts/bot-ledger-cli.md](contracts/bot-ledger-cli.md). `bot_ledger.py` holds `ledger_path`,
`locked_update(path, fn)` (lock `path.lock`, parse, validate, apply, validate, atomic replace) and
`write`; `queue.py` imports them and its own copies go (no duplicated lock code, per `mise run
duplication`).

### Schema

`.claude/skills/speckit-autopilot/schemas/bot-ledger.yml` gains
`owner: {type: string, required: false, about: "session id of the bot acting on this ledger"}`. Then
`scripts/autopilot/schema.sh drift --fix` regenerates the `bot-ledger` block of
`.claude/skills/orchestrator-bot/formats.md` (and every other file quoting it). `bot-status.sh`
ignores the field (unknown header fields are not rendered); confirmed by
`autopilot-bot-status.test.sh` staying green.

### Spec edits made at planning

- SC-005 counts the one `whoami` a fresh session needs for its own id (research R3).

## Test strategy

| Layer | Covers |
|---|---|
| `scripts/tests/autopilot-bot-ledger.test.sh` (new) | `select`: one ledger, latest `last_tick`, tie by mtime, empty and unreadable `last_tick` last, invalid top refuses without fallback, invalid lower ranked listed, unknown name, no ledger, refusals change no file (FR-002..005, SC-004). `owner`: OWN, FREE (absent, not live), HELD (exit 1, file byte-identical); an owner that is listed but `stopped` is passed as not live by the skill, so the script sees it as FREE (FR-018). `restarts` count. `row`, `event`, `note`, `tick`: under the lock, refuse a write that would invalidate the ledger, never reorder `units` (FR-006, SC-003). Two concurrent writers lose no update. |
| `scripts/tests/autopilot-queue.test.sh` | unchanged; proves the moved lock and write still serve `queue.sh`. |
| `scripts/tests/autopilot-schema-drift.test.sh`, `autopilot-schema.test.sh` | the `owner` field validates, `formats.md` is in sync. |
| `scripts/tests/autopilot-bot-status.test.sh` | status block unchanged by a ledger with `owner`. |
| Quickstart scenarios (agent-run, recorded in the PR) | US1 to US3 and the edge cases that depend on MCP tools (healthy children get no send, dead child restart, asking re-ask, half reset, depth refusal, held owner). |

## Project Structure

### Documentation (this feature)

```text
specs/2632-orchestrator-bot-resume/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── bot-ledger-cli.md
│   └── resume-command.md
└── tasks.md             # tasks unit
```

### Source Code (repository root)

```text
.claude/skills/orchestrator-bot/
├── SKILL.md             # argument-hint, Inputs line, owner check on start and wake, Ledger and Wake and recover pointers
├── resume.md            # new: the resume steps
└── formats.md           # regenerated: bot-ledger gains owner
.claude/skills/speckit-autopilot/schemas/
└── bot-ledger.yml       # owner field
scripts/autopilot/
├── bot-ledger.sh        # new wrapper
├── bot_ledger.py        # new: select, owner, restarts, row, event, note, tick; shared lock and write
└── queue.py             # imports ledger_path, locked write from bot_ledger.py
scripts/tests/
└── autopilot-bot-ledger.test.sh   # new
```

**Structure Decision**: skill text plus one helper script in `scripts/autopilot/`, the same layout
as `queue.sh` (#2591); tests in `scripts/tests/`, which the gate runs.

## Complexity Tracking

None.
