# Autopilot and Spec Kit: what built-in Claude Code features can replace

Issue #2559. Research only: nothing is removed or changed by this document.

## 1. What Claude Code offers

Installed version: `claude --version` = **2.1.337** (2026-12-16). Docs read the same day:
`https://code.claude.com/docs/en/` pages `skills`, `commands`, `hooks`, `sub-agents`,
`scheduled-tasks`, `changelog`. The changelog's newest entry is **2.1.348** (2026-12-15), so the docs
describe a newer version than the one installed. Facts marked [sum] come from a page summary, not
verbatim text. Not read: the `goal`, `routines`, `workflows`, `agent-view`, `github-actions`,
`costs` and `monitoring` pages.

| Built-in | What it does | Source | In installed 2.1.337 session? |
|---|---|---|---|
| `/goal` | Keeps working across turns until a condition is met or the goal is cleared | docs `commands` | **No**: not in the live skill list. Documented in the 2.1.348 docs; the version that added it is unknown |
| `/ship` | Commit, push, open a GitHub PR; args `[level] [pr] [+bot]` [sum]; companions `/steward`, `/ship:review` (alias of `/code-review`) [sum] | docs `commands` | **No**, same as `/goal` |
| `/code-review` | Review a diff, PR, branch or path; levels low..ultra; `--fix`, `--comment`, `--max-findings` | docs `commands`, live skill list | Yes |
| `/simplify`, `/security-review`, `/init`, `/run`, `/verify` | Cleanup of the diff, security review of the branch, CLAUDE.md init, launch the app, confirm a change | docs `commands`, live skill list | Yes (`/verify` not in the live list) |
| `/loop` | Repeat a prompt while the session is open; self-paced 1 min to 1 h; bare `/loop` babysits the PR (review comments, CI, conflicts); expires after 30 days | docs `scheduled-tasks` | Yes |
| `/schedule` (`/routines`) | Cloud scheduled tasks, cron or one-shot, 1 h minimum interval | docs `scheduled-tasks`, `commands` [sum] | Yes |
| `/autofix-pr` | Cloud session that pushes fixes when CI fails or reviewers comment; needs `gh` | docs `commands` | Not in the live list |
| `/batch` | Splits a change into 5 to 30 units, one background subagent per unit in its own worktree, each opens a PR | docs `commands` | Not in the live list |
| `/background`, `/fork`, `/subtask`, `claude agents` | Detach a session, copy it into a background session, spawn a forked subagent, monitor agents | docs `commands` | Not in the live list |
| `/plan`, plan mode | Plan before editing; a subagent may use `permissionMode: plan` | docs `commands`, `sub-agents` | Yes (EnterPlanMode tool) |
| `/usage` (alias `/cost`), `/context`, `/insights`, OpenTelemetry | Session cost and limits, context use, HTML session report, cost and token metrics | docs `commands`, changelog 2.1.345 to 2.1.348 [sum] | Not checked live |
| Hooks | 35 events (for example PreToolUse, PostToolUse, SubagentStart/Stop, TaskCreated/Completed, Stop, PreCompact, WorktreeCreate); handlers `command`, `http`, `mcp_tool`, `prompt`, `agent` (experimental) | docs `hooks` | Yes (we use 5) |
| Subagent frontmatter | `model`, `effort`, `tools`, `disallowedTools`, `permissionMode`, `maxTurns`, `skills`, `hooks`, `memory`, `background`, `isolation: worktree`, `omitClaudeMd`, ... | docs `sub-agents` | Yes (we use `model`, `tools`) |
| Skill frontmatter | `model`, `effort`, `context: fork`, `agent`, `allowed-tools`, `hooks`, `paths`, `disable-model-invocation`; no `tools`, no `isolation` | docs `skills` | Yes |
| Workflow tool, `/workflows` | Scripted multi-step runs with progress view, pause, resume | docs `commands` [sum]; live tool list | Yes |
| Monitor, ScheduleWakeup, CronCreate | Wait on a condition without polling; self-paced wake-up; in-session cron | live tool list | Yes |
| Merge on green | **Not found** in any page read | all pages above | n/a |

Checked and found missing: a built-in "merge when CI is green", a per-run ledger, issue and PR
ownership, per-phase flow selection, and a handoff check. `/ship +bot` and `/steward` [sum] may
touch PR babysitting; the page was not read, so they are not counted on.

## 2. Number sources

#2532 (tokens per phase) and #2558 (wall time, token cost) are both closed and their tooling is on
main (`scripts/autopilot/token-report.sh`, `usage-log.py`, `time_report.py`, `scripts/autopilot-tokens.py`).
No aggregate across runs is committed, and the ledgers are gitignored, so this document has **no
measured saving**. Every token and maintenance-saving figure below is an **estimate**: size is the
file's line count today (from `wc -l`), token saving is "per run" and relative (none, low, medium,
high). One data point: the #2558 unit's own `Tokens:` line, input 28, cache read 564,757, cache write
100,242, output 10,374, shows that a run is dominated by cache reads, so fewer calls and a smaller
skill text matter more than shorter output. Follow-up issues must measure before they start.

## 3. Map

Verdict: **replace** (built-in covers it), **wrap** (built-in does the core, we keep a thin
wrapper), **keep**. Cost: S under a day, M a few days, L more. Saving: estimate. Risk: L/M/H.

### 3.1 Spec Kit skills (all 18, `.claude/skills/speckit-*`)

None of the Spec Kit skills has a built-in equivalent: the built-ins cover review, planning mode and
scheduling, not a spec to tasks chain with templates. Plan mode is the closest to plan and tasks but
writes no artifact under `specs/`.

| Skill (lines) | What it does | Closest built-in | Not covered | Verdict | Cost | Saving | Risk |
|---|---|---|---|---|---|---|---|
| specify (348) | spec.md from a description | plan mode | template, FR and scenario ids, checklists | keep | n/a | none | n/a |
| clarify (294) | up to 5 questions, answers into spec | plan mode questions | encoding into spec | keep | n/a | none | n/a |
| plan (169) | plan.md and design artifacts | plan mode | templates, constitution check | keep | n/a | none | n/a |
| tasks (218) | dependency-ordered tasks.md | none | milestones, task ids | keep | n/a | none | n/a |
| implement (229) | executes tasks.md | none (`/batch` splits work, not tasks.md) | task ticking, TDD hooks | keep | n/a | none | n/a |
| converge (279) | appends unbuilt work to tasks.md | none | spec vs code check | keep | n/a | none | n/a |
| analyze (265) | cross-artifact consistency | `/code-review` reviews code, not artifacts | artifact rules | keep | n/a | none | n/a |
| checklist (386) | requirement-quality checklists | none | n/a | keep | n/a | none | n/a |
| constitution (182) | principles file | `/init` writes CLAUDE.md only | principle versioning | keep | n/a | none | n/a |
| taskstoissues (112) | tasks to GitHub issues | none | task-to-issue mapping | keep | n/a | none | n/a |
| tdd-setup (216), tdd-plan (279), tdd-run (317), tdd-verify (274) | TDD profile, test list, red-green loop, audit | none | the whole loop and evidence | keep | n/a | none | n/a |
| bugfix-report (102), bugfix-patch (99), bugfix-switch (37), bugfix-verify (109) | bugfix flow on spec artifacts | none | spec patching | keep | n/a | none | n/a |

Possible saving inside them: the skills under `.claude/skills/` total 4,368 lines, and
every one is loaded only when invoked, so the per-run token cost is in what a unit reads, not in the
catalogue. Trimming them is a separate effort (`measure-skill.sh` exists for that) and not a
replacement by a built-in.

### 3.2 Autopilot flows and phases (`speckit-autopilot/flows`, `phases`, `tasks`)

| Part | What it does | Closest built-in | Not covered | Verdict | Cost | Saving | Risk |
|---|---|---|---|---|---|---|---|
| flow `feature` + phases 1-spec to 5-close, 6-record | Spec, plan, tasks, milestones, close, one PR each | `/batch`, Workflow tool | spec chain, milestone PRs, reviews A and B, ledger | keep | n/a | none | n/a |
| flow `bugfix` | spec patch plus regression test | none | spec patch | keep | n/a | none | n/a |
| flow `bug` (phase 0-bug, Q-quick) | red test, fix, review A | `/code-review`, `/verify` | BUG record, ledger | wrap | S | low (review text) | L |
| flow `chore` | one unit, one PR | `/ship` (not installed) | docs-only check, ledger, flow check | wrap | S | low | L |
| flow `plan` (plan-epic, create-tasks) | epic into task issues | plan mode | issue creation, `plan-tasks.sh` | keep | n/a | none | n/a |
| `flows/choose`, `switch`, `cost` | pick flow, switch flow, model and effort table | agent frontmatter `model`, `effort` | flow choice, caps | wrap (move the table to agent frontmatter) | S | low | L |
| `tasks/pr.md` | commit, push, PR with title and `Refs` rules | `/ship` | `(#issue)` suffix, `Refs`, classify check | wrap, once `/ship` exists in the installed version | S | low | M |
| `tasks/review.md`, `rubrics/*`, autopilot-reviewer | review A and B in a fresh subagent | `/code-review`, `/ship:review` | review B (conformance), rubrics, verdict file | wrap | S | low to medium | L |
| `tasks/red-ci.md` | fix a red CI | `/autofix-pr`, `/loop` babysit | ledger, ownership, no force-push | wrap (try first) | S | low | M |
| `tasks/merge.md`, `wait-merge.sh` | merge on green, then handoff | none | all of it | keep | n/a | none | n/a |
| `rules/waiting.md`, `hold.sh` | wait without polling | Monitor tool, `/goal`, ScheduleWakeup | exit-code line, build-lock aware wait | wrap | S | medium (tokens per wait) | M |
| `rules/context.md`, `checkpoint.sh`, `context-hook.py` | keep context small, hand over at 150k | `/context`, `PreCompact` and `PostCompact` hooks, autocompact | handover into the ledger | keep (revisit hooks) | n/a | none | n/a |
| `rules/delegate.md`, autopilot-worker, autopilot-unit | delegate to cheaper agents | subagent `model`, `effort`, `tools` | rules on what to delegate | keep | n/a | none | n/a |
| `rules/ownership.md`, `escalation.md`, `ask.md` | ownership, six escalation categories, question banner | `AskUserQuestion`, permission modes | categories, ledger record | keep | n/a | none | n/a |
| `rules/cloud.md`, `supervised.md` | cloud threads, supervised mode | `/schedule`, `/background` | our supervision protocol | keep | n/a | none | n/a |
| `schemas/*`, `templates/*`, `references/*` | message and ledger formats | none | typed messages | keep | n/a | none | n/a |
| `tasks/handoff.md`, `handoff-check.sh` | final check and report | `/usage` for the cost line | gates and tasks check | keep | n/a | none | n/a |

### 3.3 Autopilot and orchestrator scripts (`scripts/autopilot/`, 5,789 lines)

| Script(s) | What it does | Closest built-in | Verdict | Saving | Risk |
|---|---|---|---|---|---|
| `wait-merge.sh`, `pr-state.sh`, `safe-to-remove.sh` | wait for CI, merge, PR state, safe worktree removal | none | keep | none | n/a |
| `branch-start.sh`, `follow-up.sh`, `resume.sh`, `runs-of-parent.sh` | branch base, follow-up issue, resume | `WorktreeCreate` hook, `/branch` | keep | none | n/a |
| `issue.sh`, `queue.sh`, `queue.py`, `answer.sh` | labels, claim, board status, queue, answers | none | keep | none | n/a |
| `schema.sh`, `schema.py` (759), `brief.py`, `ledger-of.sh`, `supervisor-ledger.sh` | typed formats, ledger reading | none | keep | none | n/a |
| `handoff-check.sh`, `verdict-lib.sh`, `verdict-guard.sh`, `record-verdict.sh`, `review-facts.py`, `review-snapshot.sh`, `verify-run.sh` | handoff check, review verdicts | `/code-review` produces the findings | wrap | low | L |
| `scoped-gate.sh`, `gate-hook.sh`, `diff-class.sh`, `plan-drift.sh`, `plan-tasks.sh`, `lcov_diff.py`, `preflight.sh` | gates, classification, plan checks | `PreToolUse` hooks are already used | keep | none | n/a |
| `token-report.sh`, `usage-log.py`, `time-report.sh`, `time_report.py`, `scripts/autopilot-tokens.py`, `measure-skill.sh`, `eval.py` | tokens, wall time, skill measurement | `/usage`, OpenTelemetry metrics, `/skill-doctor` | wrap (check what the metrics give per subagent) | medium (less parser code) | M |
| `hold.sh`, `supervisor-watch.sh`, `bot-live.sh`, `bot-status.sh`, `bot_status.py`, `run-status.sh` | waiting, watching, status of runs | Monitor, `/loop`, `claude agents`, `/background` | wrap | medium | M |
| `agent-hook.sh`, `read-hook.sh`, `context-hook.py`, `context.py`, `checkpoint.sh` | hooks that batch reads, cap context | hooks (these are hooks) | keep | none | n/a |
| `supervisor.sh`, `supervisor-route.sh`, `supervisor-recover.sh`, `close-out-report.sh` | supervisor loop, routing, recovery, close-out | `/background`, `claude agents`, `/schedule` | keep | none | n/a |

### 3.4 Supervisor, orchestrator bot, other skills

| Part | What it does | Closest built-in | Not covered | Verdict | Reason |
|---|---|---|---|---|---|
| `speckit-autopilot` (SKILL.md, 60 lines, README, `unit.md`) | entry, flow choice, dispatch | `/goal`, Workflow tool | all of the flows, ledger | keep | the product |
| `autopilot-supervisor` | runs many issues under a cap | `/batch`, `claude agents`, `/background` | cap, queue label, merge on green, close-out | keep | `/batch` opens PRs but does not merge, claim issues or hold a cap |
| `orchestrator-bot` (371 lines) | top-level bot, relays questions, depth limit | `/loop`, `claude agents`, `/schedule` | relay of questions, depth limit, ownership | keep (shrink later, see #2643 to #2648) | a heartbeat and wait text is the part a built-in can replace |
| `reclaim-disk` | sweeps cargo targets | none | n/a | keep | project specific |

## 4. Recommendation

Ranked by estimated saving, lowest risk first. All savings are estimates (section 2); none was
measured. Each issue starts with a measurement.

| Rank | Replacement | Verdict | Follow-up | Expected saving (estimate) |
|---|---|---|---|---|
| 1 | Review A through `/code-review` only; shrink reviewer text | wrap | #2643 | low: shorter `tasks/review.md` and agent prompt; risk L |
| 2 | Per-agent model and effort in agent frontmatter | wrap | #2648 | low: shorter `cost.md` and `phases.md`; risk L |
| 3 | Waiting with Monitor and `/loop` instead of `hold.sh`, `supervisor-watch.sh`, bot heartbeat | wrap | #2645 | medium: fewer polling calls; keeps `wait-merge.sh`; risk M |
| 4 | Token and cost data from `/usage` and OpenTelemetry | wrap | #2644 | medium: less parser code (`usage-log.py`, `autopilot-tokens.py`); risk M |
| 5 | `/autofix-pr` for red CI | wrap if it works | #2646 | low to medium; needs three trial PRs; risk M |
| 6 | `/ship` for commit, push, PR; `/goal` for until-done loops | wrap | #2647 | low to medium; **not in installed 2.1.337**, so upgrade first; risk M |

**What stays ours, and why**

- All 18 Spec Kit skills: no built-in produces spec, plan, tasks and TDD artifacts.
- Merge on green (`wait-merge.sh`, `tasks/merge.md`): not found in any read page.
- The ledger, the typed schemas, ownership, escalation, handoff check: no built-in holds run state
  across sessions.
- The supervisor and the bot: `/batch` and `claude agents` start and watch work but do not claim
  issues, hold a cap, merge or relay questions.
- The flows (bug, bugfix, feature, chore, plan): flow choice and its checks are policy.
- Hooks and the `context` scripts: they already use the built-in hook mechanism.

**Open points**

- `/goal`, `/ship`, `/autofix-pr` and `/batch` are in the docs but not in the installed session: a
  version bump (or the live list of the upgraded version) decides rows 5 and 6.
- Pages not read (`goal`, `routines`, `workflows`, `agent-view`, `github-actions`, `costs`,
  `monitoring`) may change rows 3 to 6.
- Only this document is added in this ticket; the follow-ups are filed, not started.
