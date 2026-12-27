# Spec Kit autopilot

```
/speckit-autopilot #553                  flow and effort from the issue's labels
/speckit-autopilot bugfix #702           you name the flow
/speckit-autopilot chore low #587        you name the flow and the effort
/speckit-autopilot plan #2286            plan an epic: plan, milestones, one task each (plan:file #2286 keeps it in the repo)
/speckit-autopilot <feature idea>        no issue yet: the agent opens one
/speckit-autopilot bug: <report>
/speckit-autopilot resume
```

Many issues at once, under a cap and a resource gate: the `coordinator` skill (supervisor mode)
(`.claude/skills/coordinator/supervisor.md`) starts one `/speckit-autopilot #<n> supervised`
session per queued issue and records them in `.autopilot/supervisor.md`. On every wake it recovers
its dead and stalled runs (restart, nudge, interrupt and resume, or escalate once; `supervisor.sh
recover`, `specs/1814-supervisor-watch-recovery`).

You give one prompt or one GitHub issue. The agent picks the lightest flow that fits, does the
work, reviews every artifact and diff itself, and merges to `main`. It asks you only for decisions
that are yours (see [When you are asked](#when-you-are-asked)). When all PRs have merged, it closes
the issue and tells you the worktree can be removed.

## Flows

| Flow | For | What runs | What it skips |
|---|---|---|---|
| **bug** | broken behaviour no spec covers, or whose spec stays as it is | one unit: reproduce, failing test, fix, review A at `medium`, cheap checks, one PR | spec, clarify, plan, tasks, BUG record, review B, close |
| **bugfix** | broken behaviour a spec describes wrongly or misses | BUG record and spec patch with a reviewer, then one milestone: regression test, fix, review A at `medium`, gates, one PR | spec, clarify, plan and tasks units, review B, close |
| **feature** | new behaviour | spec, clarify, plan, tasks (design PR), one reviewed PR per milestone with reviews A and B, close | nothing |
| **chore** | CI, build, tooling, tests, docs, dependency or config bumps; nothing a user sees | one unit: failing test for a code change, the change, review A at `low`, the cheap checks that fit the diff, one PR | every Spec Kit skill, review B, visual pass, close |
| **plan** | an epic: its plan, milestones and tracker tasks | a plan unit (in the epic body by default, or `specs/<epic>-<slug>/plan.md` in a PR), a fresh-context review, then one task per milestone from the issue template with `flow:*` and `effort:*` labels, parent and blocked-by set. It never closes the epic, never implements | code, tests, milestone units, close |

Every flow keeps a GitHub issue, a failing test first for a code change, cheap local checks, a fresh
reviewer and green CI, the only full gate. A unit that finds its flow wrong stops and names the right one; the agent
switches, and asks you first when you had named the flow yourself.

## Labels

The agent reads the issue's labels to choose, and writes its choice back, so the issue always says
what the run does.

| Label | Means |
|---|---|
| `flow:bug`, `flow:bugfix`, `flow:feature`, `flow:chore`, `flow:plan` | run that flow |
| `plan:issue`, `plan:file` | where a plan lives: the epic body (default) or `specs/<epic>-<slug>/plan.md` |
| `effort:low` | the cheaper model (Sonnet) for a bug, bugfix or chore unit; with `bug` alone, the bug flow |
| `effort:high` | the session model; with `bug` alone, the bugfix flow; lets a chore pass the size cap |
| `bug` | without a `flow:*` label, broken behaviour: bug or bugfix flow |
| `enhancement` | new behaviour: feature flow |
| `documentation` | chore flow |
| `in-progress` | a run has claimed the issue; set at the start, removed when the issue is closed |

What you type in the command wins over labels, and labels win over the agent's reading of the
text. When labels and text agree, the agent does not ask. When labels conflict with each other
(two `flow:*` labels) or with the text (`bug` on new behaviour), it asks exactly one question.
An unlabelled issue is read by its text. A run started from text looks for an open issue for the
same work first, and otherwise opens its own, labelled.

The issue number is the run's ID: a feature's spec lives in `specs/<issue>-<slug>`, so two runs
never take the same number. A bugfix record is `BUG-<issue>`, and every PR title of the run ends
with `(#<issue>)`, so the PR list shows which issue each PR serves.

## How it is built

The session you start only orchestrates: it chooses the flow, keeps the issue, asks you, waits on
CI and merges, routed by [SKILL.md](SKILL.md). Each unit of work runs in a fresh subagent that
reads [rules/unit.md](rules/unit.md) and only the task files its flow lists. Every step is one
small file, at most 60 lines (checked by `scripts/tests/autopilot.test.sh`), so nobody loads
rules for steps it does not run.

## The feature flow

```mermaid
flowchart TD
    START(["Issue or prompt"]) --> TRIAGE{"Which flow? Command, then labels, then text"}

    TRIAGE -->|"bug, bugfix, chore"| LIGHT[["One or two units, one PR"]]
    LIGHT -->|"new behaviour"| SPEC
    LIGHT -->|"merged"| DONE

    TRIAGE -->|feature| SPEC["speckit-specify"]
    SPEC --> SREV["Reviewer: spec rubric"]
    SREV -->|"changes, max 3 rounds"| SPEC
    SREV -->|clean| CSCAN["speckit-clarify, rounds in one unit"]

    CSCAN --> CQ{"Questions left?"}
    CQ -->|none| PLAN
    CQ -->|yes| CTRI{"Repo settles it?"}
    CTRI -->|yes| CAUTO["Agent answers, cites evidence"]
    CTRI -->|"no: a real decision"| H1["ACTION REQUIRED: batched questions"]
    CAUTO --> CSCAN
    H1 --> CSCAN

    PLAN["Plan unit: speckit-plan"] --> PREV["Reviewer: plan rubric"]
    PREV -->|changes| PLAN
    PREV -->|clean| TASKS["Tasks unit: speckit-tasks"]
    TASKS --> MCUT["Cut milestones"]
    MCUT --> ANA["speckit-analyze, tasks review, checklists"]
    ANA -->|"changes, max 3 rounds"| PLAN
    ANA -->|clean| PR2["Design PR: spec, plan, tasks, milestones"]

    PR2 --> MLOOP[["Milestone loop, one PR per milestone"]]
    MLOOP --> MORE{"More milestones?"}
    MORE -->|yes| MLOOP
    MORE -->|no| CLOSE["tdd-verify; converge unless every review B was clean"]
    CLOSE -->|"unbuilt work: new milestone"| MLOOP
    CLOSE -->|complete| FIN["Close PR: spec Closed, ledger done"]
    FIN --> DONE(["WORK COMPLETE: worktree safe to remove"])

    ESC["ACTION REQUIRED: escalation"]
    SREV -.->|"not converging"| ESC
    ANA -.->|"not converging"| ESC
    MLOOP -.->|blocked| ESC

    classDef human fill:#ffe0e0,stroke:#c00,stroke-width:2px,color:#000
    classDef pr fill:#e0f0ff,stroke:#06c,color:#000
    class H1,ESC human
    class PR2,FIN pr
```

### One milestone

```mermaid
flowchart TD
    M0["Reset branch to origin/main after previous PR MERGED"] --> M1["speckit-implement: this milestone only"]
    M1 --> M2["tdd-run: red, green, refactor"]
    M2 --> GATE["scoped gate (changed crates), review A: code-review high meanwhile"]
    GATE -->|"red, or A finds a real issue: fix"| GATE
    GATE -->|"green, A clean"| REV["Review B once, on Sonnet, and visual-pass if visuals changed"]
    REV -->|"real findings, max 3 rounds: fix"| GATE
    REV -->|clean| PR["Update ledger, push (fast-forward), open PR"]
    PR --> CI{"ci complete"}
    CI -->|"red in this flow's code"| FIX["systematic-debugging, fix, push"]
    FIX -->|"attempts 1 to 3"| CI
    FIX -.->|"attempt 4"| ESC["ACTION REQUIRED"]
    CI -.->|"red outside this flow"| ESC
    CI -->|"no checks"| DIAG["Conflict? Approval? Outage?"]
    DIAG --> CI
    CI -->|green| MERGE["wait-merge.sh: verdict guard, then merge pinned to the head, confirm MERGED"]
    MERGE --> SHIP(["Milestone shipped on main"])

    classDef human fill:#ffe0e0,stroke:#c00,stroke-width:2px,color:#000
    class ESC human
```

### The bugfix flow

```mermaid
flowchart TD
    B0(["bugfix: your report"]) --> REPRO["systematic-debugging: reproduce on origin/main"]
    REPRO --> RQ{"Reproduces?"}
    RQ -.->|no| ESCR["ACTION REQUIRED: missing detail"]
    ESCR -.->|"your answer"| REPRO
    RQ -->|yes| OWN{"Which spec owns it?"}
    OWN -->|"none, or the spec is right"| LIGHT["Bug flow: fix without a spec change"]
    OWN -->|"behaviour never specified"| FEAT["Feature flow from speckit-specify"]
    OWN -.->|"a feature still in flight"| ESCO["ACTION REQUIRED: blocked by outside work"]
    OWN -->|"a Closed spec"| REP["bugfix-report: BUG-k.md and ledger"]
    REP --> PATCH["bugfix-patch: requirement, reopened and fix tasks"]
    PATCH --> VER["bugfix-verify, then fresh reviewer: bug rubric"]
    VER -->|"changes, max 3 rounds"| PATCH
    VER -->|clean| SIZE{"New behaviour, or more than 10 tasks?"}
    SIZE -->|yes| FEAT
    SIZE -->|no| RED["Regression test fails on origin/main"]
    RED --> MS[["One milestone: fix, gates, review A, PR, CI, merge"]]
    MS --> BDONE(["WORK COMPLETE: BUG-k fixed"])

    classDef human fill:#ffe0e0,stroke:#c00,stroke-width:2px,color:#000
    classDef pr fill:#e0f0ff,stroke:#06c,color:#000
    class ESCR,ESCO human
    class MS pr
```

A bugfix gets no design PR or close unit. The BUG record, spec patch, regression test and fix
ship in one PR. If the fix is new behaviour, the bug becomes input to the feature flow.

## When you are asked

The agent asks you only for product decisions, constitution conflicts, irreversible actions,
missing access, things that will not converge, or a plan that proved false. Every question arrives as
a `🛑 ACTION REQUIRED FROM YOU` banner and a push notification. The agent handles everything else
itself. See [rules/escalation.md](rules/escalation.md) and [tasks/ask.md](tasks/ask.md).

## Ownership

The agent owns only its worktree, branch, feature directory (or BUG record) and the PRs in its
ledger. It never touches other sessions' work and never deletes the worktree. Remove the worktree in
micold IDE to clean up.

## Resuming

The ledger is `specs/<issue>-<slug>/autopilot.yml` (or `autopilot-<issue>.yml` when a spec has one per issue) for a feature, `bugs/BUG-<issue>.autopilot.yml` beside
the BUG record for a bugfix, and `specs/quick/<date>-<issue>-<slug>.autopilot.yml` (not committed)
for a bug or chore. It holds the flow, the unit at work, PRs, milestones, every decision (and who
made it), declined review findings, and follow-ups. After a crash or `/clear`, run
`/speckit-autopilot resume` in the same worktree. It finds the unfinished ledger that records this
worktree's branch.

## Files

- [SKILL.md](SKILL.md): the router: which file to read when
- [flows/](flows/): choosing the flow and effort, one file per flow with the task files each unit
  reads, and switching
- [tasks/](tasks/): one file per step, for a unit (spec, clarify, plan, tasks, implement, verify,
  gate, pr, close, bug, bugfix, chore, review) or the orchestrator (issue, dispatch, merge, ci,
  ask, handoff, resume)
- [rules/](rules/): rules shared by several tasks, each written once: unit, context, waiting,
  delegating, ownership, escalation, [supervisor-close-out.md](rules/supervisor-close-out.md) (the supervisor's verify, follow-up, report and safe-to-remove step)
- [rubrics/](rubrics/): one file per review rubric
- `phases/`, `references/`, `unit.md`: pointers for runs that started before the split
- [schemas/ledger.yml](schemas/ledger.yml): the ledger (`schema.sh new ledger` creates one)
- `scripts/autopilot/`: `resume.sh`, `branch-start.sh`, `wait-merge.sh`, `handoff-check.sh` run the fixed sequences, one call each; `scripts/autopilot/premerge-check.sh <unit> <pr>` answers, read only, whether the guard would let the PR merge, with one `reason=<slug>`; `ledger-repair.sh` fills the two ledger gaps the check can name and that are derivable without guessing (`worktree_branch`, the PR link); `plan-drift.sh` compares a milestone's diff to the paths its tasks name and reports unplanned and missing files; `review-snapshot.sh` records what a review round saw, so the next round reviews only the fix diff; `brief.py` prints just the part of a spec artifact a step needs; `context.py` tells a unit when its context passed 150k, so it hands over to a fresh one; `checkpoint.sh` is a unit's one probe at each checkpoint and records each finished phase's time and tokens (`record_phase.py`); `scoped-gate.sh` checks the changed crates between review rounds; `gate-hook.sh` is the PreToolUse hook that blocks another flow's PRs, `--delete-branch`, `--admin` and force pushes (a push needs no local gate: CI is the gate); `tests/` holds pressure scenarios that check the rules still hold after a skill change; `read-hook.sh` is the PreToolUse hook that blocks a whole `Read` of a long file or of the ledger; `hold.sh` waits for a gate, a subagent or a unit and comes back before the prompt cache expires; `context-hook.py` is the PostToolUse hook that tells a unit when its context passed 150k, and when it makes one read-only call after another; `measure-skill.sh` estimates the tokens each role loads; `agent-hook.sh` is the PreToolUse hook that stops a subagent spawning `general-purpose`; `ledger-of.sh` finds a run's ledger for the hooks, also from a worktree where a unit prepares a later milestone; `run-status.sh` prints one state of a run (`running`, `waiting-ci`, `asking`, `stuck`, `blocked`, `done`, `dead-no-ledger`) from its ledger and GitHub, for a supervisor, with `--json`; `supervised.sh` says whether a run is supervised (`AUTOPILOT_SUPERVISED` or the ledger's `supervised: true`), in which case an escalation ends the turn instead of blocking on `AskUserQuestion`; `answer.sh` records the `resume <answer>` that comes back in `decisions` and clears `escalation`; `issue.sh` opens or claims the run's GitHub issue, writes its flow and effort labels, shows the run's status on a Projects v2 board or in one edited comment (`issue.sh status`), and closes it at the handoff; `verify-run.sh` verifies one finished run read-only from any worktree (the handoff check through `run-status.sh`, then its issue closed with `flow:` label and no `in-progress`) and prints `VERIFIED` or `NOT DONE` with what remains; `follow-up.sh` turns a `NOT DONE` into the supervisor's next action (`SEND`, `RESUME`, `SKIP`, `HOLD`, `ESCALATE` after three follow-ups) and keeps the count in the supervisor ledger; `close-out-report.sh` prints Completed, Not done, Escalated and Safe to remove over a supervisor's own runs (`--parent`, `--rows`); `safe-to-remove.sh` prints `SAFE` or `KEEP <reason>` per worktree and a `REMOVE` request only when the supervisor ledger has `- **Auto-remove**: yes`, and removes nothing itself; [rules/supervisor-close-out.md](rules/supervisor-close-out.md) is the rules file that documents the step
- A supervised run only writes its banner; the `coordinator` skill (supervisor mode) batches the `asking` runs' questions into one `AskUserQuestion` and one notification (`supervisor.sh route`, `specs/1815-supervisor-question-routing`).
