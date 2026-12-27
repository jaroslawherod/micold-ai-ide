---
name: autopilot-issue
description: MANDATORY before filing, editing, reporting or queuing ANY GitHub issue, for any reason (bug found mid-task, follow-up, flaky test, review finding, user request, plan task) — "file an issue", "create a ticket", "open a bug for this", "report this", "queue this" — and when an issue about to be started lacks a type label, a `flow:*` label or acceptance criteria. Classifies it (type, flow, effort, area) and writes the body as outcomes, not implementation.
user-invocable: true
---

# Filing an issue autopilot can run

Applies to every issue report, not only autopilot runs: any session, any reason.

A worker thread starts from the issue and nothing else: no chat, no memory of why. The issue says
**what outcome is wanted and how anyone will know it is reached**. It does not say how to build it:
file names, function names and designs go stale before the work starts, and the spec and plan
steps own them.

## 1. Classify: four labels, always

| Label | Choose | Why it matters |
|---|---|---|
| **type** (exactly one) | `bug` broken behaviour; `enhancement` new behaviour; `documentation` docs only; `chore` CI, build, tooling, tests, deps | `create_worktree` with `github_issue` derives the branch type (`fix`, `feat`, `docs`, `chore`) from it. None: it fails with "Select a type" and the first call is wasted |
| **`flow:*`** (exactly one) | by [flows/choose.md](../speckit-autopilot/flows/choose.md): `bug`, `bugfix`, `feature`, `chore`, `plan` | the flow the run takes, and what it costs |
| **`effort:*`** | `high` or `low` only when it differs from the flow's default ([flows/cost.md](../speckit-autopilot/flows/cost.md)); else none | the session model and the review depth |
| **`area:*`** (one, or none) | the nearest of `gh label list` | routing and filtering |

Type and flow agree: `bug` with `flow:bug|bugfix`, `enhancement` with `flow:feature`,
`documentation` or `chore` with `flow:chore`, an epic with `flow:plan` (type `enhancement`). They
disagree, or two flows fit: write the doubt in the body (which flows fit and why) and file with the
best fit; do not guess silently.

## 2. Write the body: ready means a worker can start

Required, in the user's words, in this order. These are the `issue` schema's fields
(`scripts/autopilot/schema.sh new issue`):

- **Goal**: the problem and who has it, then the wanted result. One short paragraph: *why now*
  and *what changes for the user*. A bug: what happens, what should happen, how to see it
  (steps, version or environment, the observed message); no suspected cause unless certain.
- **Scope**: what is in, and what is **explicitly out**. Out-of-scope lines stop a worker
  from growing the task.
- **Acceptance**: observable results, one per line, each checkable by someone who did not write the
  code ("a removed daemon disappears from the list within a minute"). Not "implement X". A bug's
  first line is the symptom gone.
- **Depends**: issue numbers that must merge first (`[]` when none). Mark `blocked` only when real.
- **Context** (optional): a link to the spec, epic, discussion or earlier issue. A link, not a copy.

Rules:

- **Outcomes, not implementation.** No file paths, function names, struct fields or step lists.
  A constraint that is a decision (a protocol must stay compatible, a flag must default off) is an
  outcome: state it. If the user supplied a technical idea, keep it as one line under "Context:
  suggestion, not a requirement".
- **One deliverable per issue.** Several independently shippable results: file an epic
  (`flow:plan`) whose tasks are the slices, or several issues with `depends`.
- **Small enough for one run**, large enough to be worth one. Anything a worker could not finish in
  one PR chain is an epic.
- **Title**: one line, the task in the user's words, imperative or noun phrase, no `feat:` prefix
  (the PR and the branch carry the type).
- **Unknowns are questions, not guesses.** A missing decision that is the user's (scope, behaviour
  with two fair readings) is asked now, in one batch, before filing; it is not left for a worker to
  guess. A decision a worker can settle from the code stays out of the issue.
- **Search first**: `gh issue list --state open --search "<key words>"`. An open issue for the
  same work: extend that one.

## 3. File it

1. Fill the template: `scripts/autopilot/schema.sh new issue`, set `flow`, `effort` and `labels`.
2. Validate and render: `scripts/autopilot/schema.sh validate issue <issue.yml>`, then
   `schema.sh render issue <issue.yml> > body.md`. **Only filing:** `gh issue create --title ... --body-file
   body.md --label <type>,flow:<flow>[,effort:<level>][,area:<area>]`. Do not use `issue.sh file` or `new`
   for that: they also mark the issue `in-progress`, assign it and comment a branch, which claims it for a
   run. **Starting the run now:** `scripts/autopilot/issue.sh file <branch> <issue.yml>` sets `flow:*` and
   `effort:*` and adds `bug` or `enhancement` for the bug, bugfix and feature flows only, so for a chore or
   docs issue add the type yourself: `gh issue edit <n> --add-label chore` (or `documentation`).
3. Check: `scripts/autopilot/issue.sh labels <n>` shows one type label, one `flow:*`, the `area:*`.
4. Only then queue or start it.

## Red flags

| Thought | Reality |
|---|---|
| "The body can list the files to change" | They are stale by the time a worker starts. Say the outcome. |
| "Acceptance: it works" | Not checkable. Name the observable result. |
| "The flow label is enough, skip the type" | `create_worktree` fails without a type label. |
| "I'll file it and let the worker work out what is wanted" | The worker has no chat. Ask the user now. |
| "One issue for the whole feature plus cleanup" | One deliverable per issue, or an epic. |
