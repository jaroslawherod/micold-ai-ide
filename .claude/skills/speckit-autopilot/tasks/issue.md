# Task: keep the run's GitHub issue (orchestrator)

When: at entry, once the flow and level are chosen; on a flow switch; at the handoff. **Every run
has an issue.** Its number is the run's ID: the feature flow's spec directory is
`specs/<issue>-<slug>`, a bugfix record is `BUG-<issue>`, and the bug and chore ledgers carry it
in their name.

- **Mandatory:** load the skill `autopilot-issue` before filing any issue (text, parent session or plan task) and when a started
  issue has no type label (`bug`, `enhancement`, `documentation`, `chore`), no `flow:*` label or no acceptance
  criteria: add what is missing from it, or ask the user once. A worker has only the issue to go on.
- **Started from an issue** (`#<n>`, an issue URL):
  `scripts/autopilot/issue.sh start <n> <branch> <flow> [high|low]` (`flow` is `plan` for an epic). It labels the issue
  `in-progress`, `flow:<flow>` and `effort:<level>`, removes an older `flow:*` or `effort:*` that
  differs, assigns it and comments the branch. Pass a level only when one was named, labelled or
  answered. `ISSUE_TAKEN`: another flow's work; escalate as *blocked by work outside my flow*.
- **Started from text:** first `gh issue list --state open --search "<key words>" --json
  number,title,labels`. An open issue for this very work: read its labels, choose again if they
  change the flow, and `start` it. Else write the user's prompt verbatim to
  `$SCRATCHPAD/issue-body.md`, then `🤖 Opened by autopilot for this run.`, and run
  `scripts/autopilot/issue.sh new <branch> "<title>" "$SCRATCHPAD/issue-body.md" <flow> [high|low]`.
  It prints `ISSUE_NEW #<n>`, and labels the issue `bug` (bug, bugfix) or `enhancement` (feature)
  beside its flow. The title is the task in one line, in the user's words, with no `feat:` prefix.
- **From the issue template:** fill `scripts/autopilot/schema.sh new issue` (`goal`, `scope`,
  `acceptance`, `depends`, `flow`, `effort`, `labels`; [formats](../schemas/formats.md)) and
  run `scripts/autopilot/issue.sh file <branch> <issue.yml>`: it validates, renders the body and
  sets `flow:*` and `effort:*` from the fields. A parent session files its issues the same way; `depends`
  lists the issues that must merge first.
- **Record** `#<n>` as the ledger's **Issue**: pass it to the first unit, with the labels read. When
  the first unit returns, comment the ledger's path and branch on the issue (`Ledger: <path>
  (branch <branch>)`): the parent reads the unit's ledger from there, not from the transcript.
- **Switch:** `scripts/autopilot/issue.sh flow <n> <new-flow> [high|low]`
  ([../flows/switch.md](../flows/switch.md)).
- **Status** (beside the labels): `start` and `done` set it themselves; the orchestrator also runs
  `scripts/autopilot/issue.sh status <n> <state> [<pr>]` (`pr-open` once the PR exists,
  `ci-waiting`, `ci-green`/`ci-red` on the CI result, `merged` after the merge). With a Projects v2
  board (`AUTOPILOT_PROJECT_ID`, or the node id in `.github/autopilot-project`) it moves the issue
  on the board (In progress, Done); else it edits one marked status comment. `ISSUE_BOARD_NO_SCOPE`
  (exit 3): the token lacks the project scope; escalate, never change scopes.
- **Every PR of the run** ends its title with `(#<n>)` and its body with `Refs #<n>`, never
  `Closes #<n>`: the first merge would close it. The unit checks both ([pr.md](pr.md)).
- **Done:** `scripts/autopilot/issue.sh done <n> <pr>...` with every PR in the ledger, only after
  `handoff-check.sh` passes. For a milestone task of a plan epic it also updates the epic's status
  line `milestones: <closed>/<total>` and, when it was the last open task of an epic whose plan is
  `done`, closes the epic with a comment listing the merged PRs (`EPIC_CLOSED`): an epic never has a
  worktree or a session of its own. A plan unit uses `issue.sh plan <epic> <n>` instead, which never
  closes the epic. A run that stops unfinished leaves the issue open and labelled.
- **Tokens:** every flow posts the units' `Tokens:` lines as an issue comment at the handoff
  ([handoff.md](handoff.md) step 2): the only record of a bug or chore run, whose ledger is not committed.

Next: [dispatch.md](dispatch.md) at entry; the WORK COMPLETE message at the handoff.
