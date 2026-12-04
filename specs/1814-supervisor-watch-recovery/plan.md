# Implementation Plan: Autopilot supervisor M3: watch loop with automatic recovery of dead and stuck sessions

**Branch**: `claude/project-thread-xmjcg1` | **Date**: 2026-12-04 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/1814-supervisor-watch-recovery/spec.md`

## Summary

Add the recovery step to the `autopilot-supervisor` watch loop. The split of #1813 and #1815 stays:
the **decision** is a pure bash function in a new sourced file `scripts/autopilot/supervisor-recover.sh`
(`supervisor.sh recover classify`, reproducible from fixtures, FR-014); the **effects**
(`create_session`, `send_session_input`, `interrupt_session`, `list_sessions`) stay in the skill. The
classifier reads one run's `run-status.sh --json`, the `list_sessions` metadata, the run's
*Interventions* rows, the clock and the limits, and prints one of the eight actions with a reason.
The ladder position is derived from the *Interventions* rows of the supervisor ledger plus the run's
current `since`, so a restarted supervisor continues it (FR-010, FR-011); the only extra state is an
`escalated` hint in the run row's Note, which the skill sets after reporting and clears when the
classifier says `recovered`. `supervisor-watch.sh` is not changed; the skill runs the recovery pass on
every wake, `CEILING` included (FR-012). The skill's *Restart* step 4 and *Report* sentence are
replaced (FR-001a). No Rust, no new dependency beyond `jq`.

## Technical Context

**Language/Version**: bash 3.2-compatible (macOS and Linux), `jq`; markdown skill text. No Rust.

**Primary Dependencies**: `scripts/autopilot/run-status.sh --json` (#1812: `state`, `since`,
`seconds_in_state`, `phase`), `supervisor.sh` ledger helpers and `supervisor-ledger.sh` (`sl_put`,
`sl_interventions`, #1816), `runs-of-parent.sh` (#1857), `supervisor-watch.sh` (#1813, unchanged);
MCP tools `list_sessions`, `create_session`, `send_session_input`, `interrupt_session` (called by the
skill only, never by scripts). Session metadata fields used: `ref`, `lifecycle`, `activity`,
`parent` (all in `session_row`, `crates/micold-daemon/src/mcp/tools.rs`) and the optional
`last_activity` and `context_tokens`, which main does not report today (research D6).

**Storage**: the `## Interventions` table (`| Run | When | What |`) and the run row's Note cell in the
local, gitignored `.autopilot/supervisor.md`. No remote service.

**Testing**: new `scripts/tests/supervisor-recover.test.sh` (classifier, ladder, record, escalation
text, skill grep cases); existing `supervisor.test.sh` keeps passing (its "Never ... restart" grep
case is edited with the skill). Fixtures only: no `gh`, MCP or live session.

**Target Platform**: Linux and macOS shell tooling (as `supervisor.sh`); no OS-specific calls.

**Project Type**: skill + shell helper (tooling, no GUI).

**Performance Goals**: one `run-status` read per owned run per wake plus one `list_sessions`; no
transcript read, no polling.

**Constraints**: bash 3.2 (no associative arrays); pipe-free cells (`|` stored as `/`, as `rcell`);
`supervisor.sh` row parsing must not see Interventions rows (they sit in their own section, keyed by a
branch name, not a number).

**Scale/Scope**: single-digit cap; at most a few runs classified per wake.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1: unchanged.*

- [x] **I. Test-First**: each classifier rule and each helper subcommand is preceded by a failing
  fixture case (tasks order tests first); skill text is checked by grep cases, as in #1813 and #1815.
- [x] **II. Multi-Session**: all state is per run (rows keyed by branch); a run is acted on only when
  the supervisor is its worktree parent (`runs-of-parent.sh --check` before every act, the
  classifier also refuses a session row with another `parent`); one run at a time in ascending issue
  order, each row written before the next effect; state is re-read before each effect (FR-016).
- [x] **III. Worktree**: a restart reuses the run's existing worktree (`create_session` with its
  path); no worktree is created, removed or touched, no git step is asked of the user.
- [x] **IV. Local-First**: classifier, ledger and rows are local files; no `gh` call in any
  recovery path; works offline.
- [x] **V. Rust core / client**: N/A, no application code. Invalid states are rejected as in
  `ledger set` (unknown kind, non-numeric time, missing flag: exit 2).
- [x] **VI. Linux daemons, web client**: N/A to the client; bash 3.2 and `jq` only. Windows is out
  for these autopilot shell tools, as for `supervisor.sh` (#1813): a scope limit, not a feature.
- [x] **VII. Documentation**: the skill text is the documentation; the `speckit-autopilot` README
  pointer line and `rules/supervised.md` are updated in the same change. No user-guide page
  (tooling only).
- [x] **VIII. Reusable UI**: N/A, no UI.

## Project Structure

### Documentation (this feature)

```text
specs/1814-supervisor-watch-recovery/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/recover-cli.md     # supervisor.sh recover classify|limits|record|escalation
└── tasks.md                     # /speckit-tasks, not this command
```

### Source Code (repository root)

```text
scripts/autopilot/supervisor-recover.sh               # new, sourced by supervisor.sh: `recover` family
scripts/autopilot/supervisor.sh                       # + `. supervisor-recover.sh`, `recover) recover_cmd`, usage line
scripts/autopilot/supervisor-ledger.sh                # + sl_intervention_add (writer beside sl_interventions)
.claude/skills/autopilot-supervisor/SKILL.md          # + Recover; Restart step 4, Report, Watcher edited
.claude/skills/speckit-autopilot/rules/supervised.md  # one line: the supervisor may restart a dead run (resume prompt)
.claude/skills/speckit-autopilot/README.md            # pointer line
scripts/tests/supervisor-recover.test.sh              # new: classifier, ladder, record, escalation, skill grep cases
scripts/tests/supervisor.test.sh                      # edit the case that forbids restarting
```

**Structure Decision**: `recover` is a family of `supervisor.sh` like `route`, in its own sourced
file because it is well over 150 lines (the threshold #1815 set). The writer for *Interventions*
goes into `supervisor-ledger.sh` next to its reader, so one file owns the section's shape.

## Milestones

| ID | Deliverable | Covers |
|---|---|---|
| M1 | Pure classifier: `recover limits` and `recover classify` for the stateless rules (done, foreign, grace, unreadable list, dead, blocked, asking, over cap, healthy, stalled with no rows) with env limits and clock clamp; `supervisor-recover.test.sh` fixtures | FR-001, FR-002, FR-004 (first nudge), FR-007 (choice), FR-008, FR-009, FR-014, FR-015; US1 (classification), US4, US5 |
| M2 | Ladder over *Interventions*: `sl_intervention_add`, `recover record`, row-derived rung and restart counting, progress reset by `since`, `escalated` marker and `recovered`, `recover escalation` text | FR-005, FR-006, FR-010, FR-011; US1.4, US2, US3, US6 |
| M3 | Skill and docs: *Recover* section, *Restart* step 4 and *Report* replaced, *Watcher* runs recovery on every wake, re-read before effect, failure handling, README and `supervised.md`; quickstart end-to-end fixture run (SC-001..SC-006) | FR-001a, FR-003, FR-012, FR-013, FR-016; Edge Cases; SC-001..SC-006 |

Each milestone is one PR, tests first. M2 depends on M1; M3 on M2.

## Requirement map

| FR | Where |
|---|---|
| FR-001, FR-014 | `recover classify` (one of the eight actions, plus a reason code), contracts/recover-cli.md; decision order in data-model.md |
| FR-001a | SKILL *Restart* step 4 rewritten to call *Recover*; `lost` kept for exit 2 or 3 and a past-Grace `dead-no-ledger` (`classify` prints `report lost-grace`); *Report* sentence replaced |
| FR-002 | classifier rule *dead*: session absent or stopped, state not `done`; an empty or unreadable list prints `none sessions-unreadable` (never `restart`) |
| FR-003 | SKILL *Recover* `restart`: `create_session` in the run's worktree path, prompt `/speckit-autopilot resume`, `ledger set <n> Session <id>`; refused on `done` by the classifier and re-checked before the effect |
| FR-004, FR-005 | classifier stall rule (`stuck`, or `running` idle past the limit with a known `last_activity`) and ladder rung table (data-model.md) |
| FR-006 | `escalate` once, deduped by the `escalate` row of the current episode (the Note marker only drives `recovered`); `recover escalation` prints the text with rows and limits |
| FR-007 | classifier rule *over cap*: `context_tokens` known and above the cap; at most once per `since` (row time at or after `since`) |
| FR-008, FR-009 | classifier order: `blocked` report and `asking` route before any recovery; red CI never read, so `none` |
| FR-010 | `recover record` writes `| <branch> | <epoch> | <kind> |` before the effect; ladder read back by `sl_interventions` |
| FR-011 | rung rows count only at or after the stall episode start (`since`, or `last_activity` for idle); `restart` rows count over the whole life |
| FR-012 | SKILL *Watcher*: after any exit of `supervisor-watch.sh` run *Restart* steps 2 to 3, then *Recover*; the watcher script is untouched |
| FR-013 | SKILL *Recover* step 1: only `runs-of-parent.sh --check` passes are classified; `--orphans` are reported; the classifier's `--me` check is a second guard |
| FR-015 | `recover limits` prints the three limits and their sources; env `AUTOPILOT_SUP_DWELL` (default 1800), `AUTOPILOT_SUP_RESTART_CAP` (2), `AUTOPILOT_SUP_CONTEXT_CAP` (150000); `recover escalation` prints them |
| FR-016 | SKILL *Recover* step 4: second `run-status` read and second `classify` before the effect; skip when the action differs |

## Test strategy

| Requirement | Layer |
|---|---|
| FR-001, FR-002, FR-004, FR-007, FR-008, FR-009, FR-014, FR-015 | `supervisor-recover.test.sh`: fixture run-status JSON, fixture `list_sessions` JSON, fixture ledger; classify output and exit code per rule, including the empty-list, missing-field and negative-age cases |
| FR-005, FR-006, FR-010, FR-011 | same file: fixture *Interventions* rows with times; the ladder (`none`, `nudge`, wait, `interrupt-resume`, wait, `escalate`, `none`), a second episode (escalate, new `since`, nudge, interrupt-resume, `escalate` again) and a death after a further restart escalating again (the fixture adds that `restart` row by hand after the cap: the classifier never emits `restart` at the cap; live, it is the row `recovered` records), progress reset by a newer `since`, restart count over a whole life, `record` then re-classify (US6.2), one row per `record` |
| FR-001a, FR-003, FR-012, FR-013, FR-016, Edge Cases (failure Note, row before effect, `not_found`) | grep cases over SKILL.md: the *Recover* order (ownership check, re-read, record, effect), the replaced *Restart* step 4 and *Report* sentence, *Watcher* names `CEILING`, no `read_session_output`; quickstart A walks the effects with a fake MCP |
| SC-001..SC-006 | quickstart A: a scripted multi-wake fixture (dead, stalled, over cap, healthy, foreign, escalated); counts of rows and sends asserted |
| Geometry gates, quickstart §B visual pass | none: no GUI |
