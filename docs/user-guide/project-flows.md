# The flow of a project

A worker takes its task from the issue to the pull request in fixed **actions**: is the task ready, write the plan, build,
check, review, open the pull request, and so on. What happens in an action is a **step**. Micold brings default steps, the
*light preset*. A project keeps them, or puts its own steps in its repository.

This page describes the project's files and the commands that check them; an example from the first file to the first task is
[further below](#a-flow-of-your-own-from-the-first-file-to-the-first-task). Every start of a task reads and checks these files, see
[When a task starts](#when-a-task-starts), and its worker works by them.

## The actions

| Column on the board | Actions, in this order |
|---|---|
| To do | `ready`, `choose-flow`, `prepare` |
| Plan | `write-plan`, `review-plan` |
| Implement | `build`, `check`, `review`, `open-pr` |
| Implement, when the task comes back | one of `on-red`, `on-changes`, `on-conflict` |
| Done | `hand-off` |

A project cannot add an action or a column. For each action it can put steps **before** and **after** it, **replace** it, or
**skip** it with a reason. `write-plan`, `build`, `open-pr`, `on-red`, `on-changes`, `on-conflict` and `hand-off` can be replaced but not
skipped.

The light preset does this:

| Action | Default step |
|---|---|
| `ready` | The issue has a goal, a scope and acceptance lines. Without an issue, the brief says what is to be done. If not, see [A task that is not ready](#a-task-that-is-not-ready) |
| `write-plan` | A short plan in Markdown |
| `build` | Follow the plan; for code, the test first |
| `review` | A fresh reviewer reads the change |
| `open-pr` | Rules for the title, the text and the draft state |
| `on-red` | Decide whether the code, a flaky test or CI is at fault, then act |
| `on-changes` | Answer each comment of the review |
| `on-conflict` | Merge the branch that the pull request goes into |
| `hand-off` | Check the acceptance lines on the default branch, comment the result, file follow-ups, close the issue. See [After the merge](#after-the-merge) |

`choose-flow`, `prepare`, `review-plan` and `check` do nothing until the project says what they do.

## The files

They stand in the project's [harness repository](projects.md): one flow file and a folder for each step.

```text
.micold/flow/flow.toml
.micold/flow/steps/review/step.toml
.micold/flow/steps/review/rubric.md
```

`flow.toml` says which steps run where:

```toml
framework = 1
preset = "light"

[actions.check]
replace = { run = "make test" }

[actions.review]
replace = { step = "review" }
after = [
  { step = "licences", paths = ["vendor/**"] },
  { run = "make docs", labels = ["docs"] },
]

[actions.review-plan]
skip = "plans are short here"
```

- `framework` and `preset` are required. `1` and `light` are the only values of this version.
- An entry names either `run`, one command line, or `step`, a folder of the project or a default step such as
  `micold-flow:review`.
- `paths`, `labels` and `flow` are conditions. A step runs when all that are given match; of the paths, and of the labels, one is
  enough. When a replacing step does not match, the default step runs.
- `flow` is the name that `choose-flow` chose. The light preset has only `default`; other names need a `choose-flow` of your own.

`step.toml` says what a step is:

```toml
kind = "review"
rubric = "rubric.md"
env = ["TRACKER_URL"]

[harness]
model = "claude-sonnet-5"
effort = "high"
tools = ["Read", "Grep", "Glob", "Bash"]
skills = ["house-style"]
mcp = ["tracker"]
minutes = 20
```

| Kind | Needs | Runs |
|---|---|---|
| `command` | `run`, a command line; a script of the folder is `$MICOLD_FLOW_STEP/<file>` | as a process |
| `prompt` | `instructions`, a file of the folder | in the worker's conversation |
| `skill` | `skill`, the name of a folder in `.claude/skills/` | in the worker's conversation |
| `review` | `rubric`, a file of the folder | always as a fresh agent, which did not write the change |

The `[harness]` table is optional:

- A `command` can state only `minutes`. The others can state all of it, and a `prompt` or `skill` that states more than `minutes`
  runs as a fresh agent too.
- `minutes` is from 1 to 120, on a step of `hand-off` from 1 to 30. Without it a command has 20 minutes and any other step 30. Of the
  default steps, `write-plan` has 60, and `build` and those for a task that comes back have 120.
- `model` and `effort` are the worker's when you leave them out. `effort` is `low`, `medium`, `high`, `xhigh` or `max`.
- `tools` are `Read`, `Grep`, `Glob` and `Bash` when you leave them out, for a `prompt` and a `skill` also `Edit` and `Write`. A review
  cannot have a tool that edits files or starts agents. Each entry is one tool, such as `Bash` or `Bash(git diff:*)`; a wildcard is a mistake.
- `skills` are folders in `.claude/skills/`.
- `mcp` are servers of the repository's `.mcp.json`, or `micold`. A server brings all its tools, unless `tools` names some of them, such as
  `mcp__tracker__lookup`. A tool of a server that `mcp` does not name is a mistake.

**Never put a secret into a step.** The files are stored with every task and shown to the worker. Name the variable in `env`, or as
`${NAME}` in `.mcp.json`, and set its value for the project's workers.

### The worker's instructions

A project can also give its workers instructions in plain text, in `.micold/prompts/worker.md` of the harness repository. It has two forms.

**Added.** The text follows Micold's own instructions and the list of the flow's steps, and the flow runs as usual:

```markdown
Write commit messages in English. The tests of this project need the variable `TRACKER_URL`.
```

**Replacing.** The first line is `<!-- micold: replace -->`. The rest of the file takes the place of Micold's instructions, and with
them of every action but `hand-off`: the worker gets no list of steps, and there can be no `flow.toml` beside it. The text has to say all
that a worker needs up to the merge, the tools it calls (`record_plan`, `report_pr`, `report_done`, …) included. What comes
[after the merge](#after-the-merge) it need not say: the prompt of the hand-off does.

```markdown
<!-- micold: replace -->
You are a worker of the project {{project}}, your task is {{task}}.
Record your plan with `record_plan(plan)` before you change code. …
```

Both forms know the placeholders `{{project}}`, `{{task}}` and `{{fix_rule}}`, which says whether the worker fixes
[failed checks and conflicts](coordinators.md#failed-checks-and-conflicts) without asking. `{{fix_rule}}` needs a
`micold-flow.pyz` of a release after 0.19.0. With the second form, the worker's first message still ends with the
request to call `record_plan` before it changes code.

## The flow in the project's settings

**Settings › Projects** has a group **Flow** on each project's card: what the next task of the project runs, read from
GitHub as a start reads it.

It names the harness repository and the commit that was read, and lists every action in order with its column. Each step
has its kind (command, prompt, skill or review), where it comes from (framework, preset or project) and its conditions,
and a skipped action has the project's reason. It also says when the project has no flow files of its own, and when
`.micold/prompts/worker.md` adds to the worker's instructions or replaces them; with a replacement only the hand-off is
left.

In place of the flow it shows one of two things:

- **the mistakes in the files**, all that a refused start would show, in the words of [`check`](#check), with the commit;
- **why the files could not be read or checked**, for example that GitHub refused the project's token. That is no mistake
  in your files, and the preset is not shown in their place.

**Read again** asks GitHub again, for example after you merged a change. Reading takes up to 10 seconds, runs nothing of
the project and changes nothing: no file, no task, and not whether a refused task may start. Every role that opens the
project's settings can read the group. The group also reads again when the project's repositories or the saved token
change.

Flows are read two at a time, so with many projects the later ones wait their turn. When other windows keep both turns
busy, a group says that the flows of other projects were still being read; press **Read again**.

A task that already started keeps the flow it got, so its card can list other steps than the settings.

## When a task starts

`start_task`, auto-start and **Run first** read the files of this page from GitHub, from the newest commit of the default branch of the
project's **harness repository**, with the project's token. What stands in the other repositories of the project, on other branches or
only on somebody's machine does not count. A repository without these files gives the preset.

The task keeps the flow it got: a later commit, or the choice of another harness repository, is for the tasks that start after it. See
[What a branch can change](#what-a-branch-can-change).

A start is refused, and the task stays in **To do**, when

- **the files have a mistake** (`flow_mistakes`): the coordinator reads all of them, in the words of [`check`](#check), with the
  commit they were found in. Of very many it reads the first 100 and how many more there are; `check` prints all. Correct them on
  the default branch, or set the variable that a worker lacks for the project's workers, and start the task again;
- **something could not be read** (`flow_unreadable`): GitHub did not answer in time (10 seconds; 5 where each worker has a pod of
  its own), refused the token or has no such branch, or the labels of the task's issue could not be read. A later start tries again. When the
  issue's repository is no longer one of the project's, add it again or queue the task anew. An issue that was transferred to
  another repository is not read there: queue the task anew with the issue as it is now;
- **the harness repository is not on github.com** (`flow_unreadable`), or another repository of the project is not and Micold does
  not know its default branch: Micold reads a flow and a default branch from GitHub only. Choose a repository on github.com as the
  [harness repository](projects.md#the-harness-repository). Remove each other one from the project, or
  [enter its default branch](#the-default-branch-of-a-repository-that-is-not-on-githubcom). A project without a repository on
  github.com cannot start tasks.

The card of the task in **To do** says the same, until a start succeeds:

| The card says | Below it |
|---|---|
| **Not started: the flow files have mistakes.** | Each mistake as `check` prints it, `file:line: reason`, how many more there are when it does not list all, and the commit that was read |
| **Not started: the project's flow could not be read.** | What stood in the way, what was read and GitHub's answer. For a refused token, a repository that is not there, one that is not on github.com and labels that could not be read also a link to the project's settings |

After such a refusal Micold does not start the task by itself again, with auto-start or **Run first**. The coordinator is told the
reason once, and starts the task again or moves it in its queue. Nothing of the project runs during the check: no command, no hook and
no module of it.

Two more refusals come from the host of the worker. Only the coordinator reads them, as an answer to its start, or a little later as a
start that failed where each worker has a pod of its own. **The card shows no reason for them**, so ask the coordinator when a task stays in
**To do** without one:

- **the host is too old** (`daemon_too_old`): it cannot run flows. The coordinator reads the release it needs; update the host, and start
  the task again;
- **the host does not take the flow** (`flow_refused`), for example because it cannot store it. The coordinator reads what the host said.

A worker that was started and whose session cannot run by the flow says so on the session. One reason is that its instructions are too
long: those of the flow and the [instructions you added to the project's workers](coordinators.md) are one text with room for 131,071 bytes,
although each may be within its own limit. The message has the size of both; shorten one of them.

### The default branch of a repository that is not on github.com

The project's settings have one field for it, **Default branch of …**, and it is that of the harness repository. Each repository keeps
the branch that was saved while it was the harness, so:

1. Under **Repositories**, make the repository the harness.
2. Enter its default branch and save. When the field already shows the right name, it is the one of the repository before: clear it,
   save, enter it again and save.
3. Make the repository on github.com the harness again. When the field now shows the branch of the other one, enter the right one and
   save.

Two repositories cannot be put right this way, so [remove them from the project](projects.md):

- one that was added by its path and has no URL, since the harness needs one;
- one on another host, when the project's **GitHub issues** tracker names its own repository: such a tracker works with a harness on
  its host only, so step 2 does not save.

## A task that is not ready

The first action of a worker, `ready`, looks whether the task says enough to be done. When it does not, the worker says what is
missing and stops, before it writes a plan:

- The task is back in **To do**, and its card says **Back in To do: the issue is not ready.** with each missing part below.
- The coordinator is told once, with the same list. The worker's session is stopped, and its place is free for another task.
- Micold does not start the task by itself again, and a mark **First** on it is gone.

Complete the issue, then ask the coordinator to start the task again, or choose **Run first**; when auto-start is on, moving the task in
its queue is enough too. It starts anew, with a new worker, a new branch whose name ends in `-r2`, `-r3` and so on, and the flow that the
default branch has then. The brief of a task cannot be changed: for a task without an issue, have the coordinator queue a new one that says
what was missing. Once a plan is recorded, a task counts as ready: a worker that finds something missing later asks its coordinator.

## How a flow runs

The worker takes one step at a time. It asks a program which one is next, so the order, the conditions and the counts do not depend
on its memory.

**Order.** The actions run in the order of the table above. In an action first the steps `before` it run, then the action or what
replaces it, then those `after` it. Within `before` and `after`, Micold's own come first and the project's last. Steps around a skipped
or replaced action run all the same. A task on the [fast path](coordinators.md) runs no action of Plan, and no step that is put around one,
unless its worker reports that the way it chose does not hold: then the task goes to Plan and gets a plan as any other does.

**When a step passes** depends on its kind:

| Kind | It passes when |
|---|---|
| `command` | it exits with 0. With 1 the worker fixes the cause and it runs again. Any other code means that it could not run: the worker stops and asks its coordinator |
| `prompt`, `skill` | the worker reports it done |
| `review` | a fresh reviewer finds the current commit clean. When the commit, or a file that Git does not ignore, is different after the review, the verdict does not count |

**Conditions** are looked at when the step is reached. `paths` match the files that the task changed since it left the default
branch, and those not committed yet, in each repository of the project; around `hand-off` too, when the branch is merged. `*` and `?` stop at a `/`, `**` does not: `*.md` is a file at the top,
`**/*.md` one anywhere. `labels` match in any case, and count as they were when the task started. The worker's report names each step
that did not apply, and why.

**Attempts.** After three failed attempts at one step the worker stops and asks its coordinator. It starts to count again after
the answer, and when the task comes back to Implement.

**The commit that was checked is the one in the pull request.** `check` and `review` pass for one commit without uncommitted
files. When there is a new commit before the pull request is opened, they run again, and that is one more attempt. A commit that corrects
a failure of `check` or `review` is not: the failure was counted already. So a check should
not leave files behind that Git does not ignore, and a step that changes files belongs before `check`.

**Without them the pull request is refused.** When the worker reports its pull request, Micold compares the commit that GitHub has with the
steps of `check` and `review`, those around them included. Each of them has to have passed for that commit, or not to apply to it. If one
did not, the report is refused, the answer names each missing step and what is known of it, and the task stays in Implement, also when
the checks on GitHub are green:

| The answer says | What happened |
|---|---|
| *never ran* | the worker did not come to it |
| *is under way* | it began and has no result yet |
| *failed*, *stopped* | its last result, with the reason |
| *passed for another commit*, *did not apply for another commit* | there is a newer commit since |
| *passed with uncommitted files*, *did not apply with uncommitted files* | the commit is not what was checked |

The worker then runs these steps, pushes the commit they passed for and reports again. When a step cannot pass, it asks its coordinator
and tries again after the answer. Nobody can waive a step for a task that runs, neither the coordinator nor you: when the step itself is wrong,
correct it in the flow files, or skip its action there with a reason, close the worker and queue the work again. A running task keeps the
flow it started with. A task with pull requests in several repositories goes to CI once none of them is refused. A refusal also ends when its pull
request is merged or closed, or when a newer one of the same repository is accepted.

An action that your files skip is not required, but your own steps before and after it are. A task whose workers follow a
`worker.md` that replaces Micold's instructions, or that runs on a daemon of an older release, has no required steps.

### What the card shows of the steps

The card of a task that runs has one line for its flow:

| The card says | What it means |
|---|---|
| *Step: review, review — under way* | the action and the step that the worker has in hand |
| *Steps: 5 of 11 passed* | no step is in hand; steps that are left out do not count |
| *Stopped at review, review: the coordinator is asked* | the step cannot go on by itself; the reason stands below |
| *Steps not known* | the worker follows a text of its own, runs on a daemon of an older release, or its host has not told yet |

**⋮** › **Steps** on the card lists every step in the order of the flow, for a viewer too, and follows the worker while it is open. A
finished task keeps its steps. Each one has its result:

| Result | What it means |
|---|---|
| *passed*, *failed*, *stopped* | how it ended last; *2 of 3 attempts used* counts the attempts used since the task came into this column: failures, and runs again because a commit or a file changed after it had passed |
| *did not apply* | its condition did not match, or another step took its place |
| *left out* | the task does not come by it: it is on the fast path, the action is only for one that comes back, or the worker went on without it |
| *skipped* | the project's files skip the action, with the reason they give |
| *under way*, *not reached* | the worker is at it, or was not there yet |

A step of `check` and `review` names the commit it ran for. *For an older commit* says that the pull request has a newer one since;
*with uncommitted files* says that the commit is not what was checked. While a report is refused, the card itself says so, with the pull
request, its commit and the missing steps.

**These results are what the worker says, and no proof.** The flow program writes down what the worker tells it, so a worker that
reports wrongly is not found out by it. The checks on GitHub and your approval stay what decides about a merge.

**Long commands.** A command may take up to 120 minutes, when `minutes` says so. A worker with a flow gets its longest shell call from there, at
least 10 minutes: `BASH_MAX_TIMEOUT_MS` in the project's `.claude/settings.json` does not hold for it, neither a lower nor a higher one. At its limit it is ended with everything it started, and
the worker asks its coordinator. What it leaves running when it exits is ended too. When a restart of the worker cuts it off, it runs
again.

**A command** runs with `bash -c` in the worktree of the harness repository and has these variables, beside those of the worker:

| Variable | Value |
|---|---|
| `MICOLD_FLOW_TASK` | the task |
| `MICOLD_FLOW_ISSUE` | `<owner>/<name>#<number>`, or empty |
| `MICOLD_FLOW_COLUMN` | `todo`, `plan`, `implement` or `done` |
| `MICOLD_FLOW_BASE`, `MICOLD_FLOW_HEAD` | the commit where the branch left the default branch, and the current one; in Done, those from before the merge |
| `MICOLD_FLOW_STEP` | the folder of the step, or empty for a `run` entry |
| `MICOLD_FLOW_REPOS` | a JSON list with `label`, `path`, `base` and `head` of each repository of the task |

## After the merge

A task is Done once its last pull request is merged, by Micold or by somebody on GitHub, or once its worker reported success for a task
without one. Its worker then gets one more turn, in the same conversation where that is still possible, and runs the steps of `hand-off`:
those before it, the default step or the one that replaces it, and those after it. The steps are those of the task's start, also when
the merged pull request changed the files of the flow. A task that was rejected, cancelled or ended as failed has no hand-off, and
neither has one that started before Micold ran flows.

The default step takes each acceptance line of the issue, checks it on the default branch, comments the results on the issue and
files an issue for each line that does not hold. It closes the issue when every line holds and nothing else is left in it. A step
that replaces it takes over all of this:

```toml
[actions.hand-off]
replace = { step = "announce" }
after = [{ run = "make sweep" }]
```

Whatever ran, Micold reads the issue afterwards. When it is open, the coordinator gets the event `issue_left_open` with the worker's
report. A step that leaves the issue open on purpose therefore tells the coordinator of each task.

**While it runs** the task is in **Done**. It takes no place in a column, and the tasks that come after it can start. A worker's pod
that was given back while the task waited comes back for it, and stays until the hand-off is over; then the unit is closed as before. A message for the worker reaches it until then and is refused
afterwards, and a session that you start yourself is yours: see
[After the merge](coordinators.md#after-the-merge) in *Coordinators*.

**When it does not end.** A try has 30 minutes, first for the worker to be free and then for the turn; the wait for room on its machine
does not count. When the session does not start, the turn ends without a report or the time is over, Micold tries once more, with a new
session in the same workspace if the old one did not come up. After that the hand-off is given up: the task stays Done, the worker is
closed, and the coordinator gets the event `hand_off_given_up` with the reason. It is given up at once when the coordinator closes the
worker, or when its workspace is gone.

## What a branch can change

A worker runs by a copy of the flow, made when its task starts and kept outside its worktree. It also has that copy after a
restart, in a new pod and when its session is replaced. A worker that has lost it does not go on before it has the same copy again.

| Changed on the worker's branch, or merged while it works | The worker that runs |
|---|---|
| `.micold/flow/`: the flow, a step, its rubric, instructions or script | keeps the copy |
| `.micold/prompts/worker.md` | keeps the copy |
| A skill in `.claude/skills/` or a server in `.mcp.json` that a step names | the step keeps the copy |
| `CLAUDE.md`, `.claude/settings.json`, and the skills and servers of the worktree for the worker's own use | follows the branch, as in any session |
| The project's code, its `Makefile`, its tests, and whatever else a command of a step calls | follows the branch |

So `run = "make test"` is fixed when the task starts, but the `Makefile` it reads is the one on the worker's branch, and the worker can
change it. Put what must not change into a script in the step's folder and call it as `$MICOLD_FLOW_STEP/<file>`. Whoever reviews the
pull request sees the changes to everything else.

To try another flow, merge it and start a new task.

## The commands

The commands are one file, `micold-flow.pyz`, which comes with each release of Micold from 0.19.0 on. It needs Python 3.11 or later
and nothing else, no Micold and no network. Load the one of the same release as your team's Micold, so that it has the
same rules. For the release this page describes:

```sh
curl -fLO https://github.com/jaroslawherod/micold-ai-ide/releases/download/{{MICOLD_TAG}}/micold-flow.pyz
python3 micold-flow.pyz check
```

`https://github.com/jaroslawherod/micold-ai-ide/releases/latest/download/micold-flow.pyz` is the newest one. Run the file in a checkout
of the harness repository, or name one with `--root <folder>`. It reads the files as they lie there, committed or not.

### `check`

Prints every mistake with its file and line, and ends with 1 when there is one:

```text
.micold/flow/flow.toml:4: unknown action "chek", did you mean "check"?
.micold/flow/steps/review/step.toml:6: a review cannot have the editing tool "Write"
```

It ends with 0 when there is none, and with 2 when it could not run. Two kinds of lines are no mistakes:

- `warning: …`: a step folder that no action uses.
- `not verified: a worker needs the variable TRACKER_URL`: only Micold knows which variables the project's workers have.

### `show`

Prints the combined flow: each action with its steps in order, their kind, where each comes from (`framework`, `preset` or
`project`), its conditions, and the reason of each skip. `--json` prints it for a program. The
[project's settings](#the-flow-in-the-projects-settings) show the same for the default branch on GitHub.

```text
check (implement)
  1. make test  command  project
review (implement)
  1. review  review  project
  2. licences  review  project  when paths vendor/**
  3. make docs  command  project  when label docs
```

### `copy`

`copy review` writes the default step `review` to `.micold/flow/steps/review/` and prints the lines of `flow.toml` that put it
in use; `--as <name>` gives the copy another name. Until you add those lines the flow stays as it was. It never overwrites a folder.

### In the project's CI

On GitHub, a job checks the files of each pull request with the action of the same release:

```yaml
name: flow
on: pull_request
permissions:
  contents: read
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v5
      - uses: jaroslawherod/micold-ai-ide/flow@{{MICOLD_TAG}}
```

The job fails when there is a mistake, and its log has the same text as `check` on your machine. The action uses the
`python3` of the runner, 3.11 or later, which `ubuntu-latest` has; on another runner put `actions/setup-python` before it. When the
files are in another folder than the checkout's top, name it with `with: { root: <folder> }`.

In any other CI, load the file and run `python3 micold-flow.pyz check`.

## A flow of your own, from the first file to the first task

A small Python project has a test script, `test.sh`. Its owner wants three things: the test script as the check, a reviewer that
recounts by hand, and a look at the licences when something under `vendor/` changes. All else is to stay as the light preset has it.
You need a checkout of the [harness repository](projects.md) and the program from [The commands](#the-commands).

**1. Start with a copy of the default reviewer.** In the checkout:

```sh
python3 micold-flow.pyz copy review --as count
```

It writes `.micold/flow/steps/count/` with `step.toml` and `rubric.md`, and prints the lines that put the step in use. Keep of
`rubric.md` what suits you, and add your own rule to it:

```markdown
Take one file of the tests, count its words by hand, and compare with what the program prints.
```

In `step.toml`, say how the reviewer runs. It may run commands that look at the change, and nothing else:

```toml
kind = "review"
rubric = "rubric.md"

[harness]
model = "claude-sonnet-5"
effort = "high"
tools = ["Read", "Grep", "Bash(git diff:*)"]
```

**2. Write the step for the licences** as a folder with a script, so that no branch can change what it does.
`.micold/flow/steps/licences/step.toml`:

```toml
kind = "command"
run = 'sh "$MICOLD_FLOW_STEP/licences.sh"'
```

`.micold/flow/steps/licences/licences.sh`, which ends with 1 and names each folder without a licence:

```sh
missing="$(find vendor -mindepth 1 -maxdepth 1 -type d ! -exec test -e {}/LICENSE \; -print)"
[ -z "$missing" ] || { echo "no LICENSE in: $missing"; exit 1; }
```

**3. Put the steps in their places**, in `.micold/flow/flow.toml`:

```toml
framework = 1
preset = "light"

[actions.check]
replace = { run = "sh test.sh" }

[actions.review]
replace = { step = "count" }
after = [{ step = "licences", paths = ["vendor/**"] }]
```

**4. Check and read it.** `python3 micold-flow.pyz check` names each mistake, and `show` prints what a worker will do. These are the
actions that changed:

```text
check (implement)
  1. sh test.sh  command  project
review (implement)
  1. count  review  project
  2. licences  command  project  when paths vendor/**
```

**5. Merge the files into the default branch**, by a pull request like any other change. A start reads them from there only.

**6. Start a task.** Its worker works in this order:

1. `ready`, `write-plan` and `build`, as the preset has them.
2. `sh test.sh`. When it ends with 1 the worker corrects the code, commits, and the script runs again. With any other code it
   could not run, 127 for a program that is not there for example: the worker stops and asks its coordinator.
3. A fresh agent with your rubric, your model, effort and tools. When it finds something, the worker corrects it, `sh test.sh` runs for the
   new commit, and another fresh agent reviews that.
4. `licences`, if the task changed a file under `vendor/`. If not, the worker's report says that the step did not apply.
5. `open-pr`, and the pull request waits for its checks and for you.

To change the flow later, change the files and merge again. The tasks that run keep theirs, see
[What a branch can change](#what-a-branch-can-change).

## Mistakes

| The text says | What to do |
|---|---|
| `not valid TOML: …` | Correct the syntax at that line |
| `states no framework version`, `states no preset` | Add `framework = 1` and `preset = "light"` |
| `needs version … of the flow framework` | The file is for another version of Micold than the one that reads it |
| `unknown action`, `key`, `kind`, `preset`, `flow` or `effort` | Correct the name; the nearest known one is given |
| `… must be …` | The value has another form than that key needs, such as a text in place of a list |
| `an entry names exactly one of step and run` | Give each entry one of the two |
| `states no kind`, `a … needs …` | Add `kind`, or the key that the table of kinds asks for |
| `not valid JSON: …` | Correct the syntax of `.mcp.json` |
| `is not UTF-8 text`, `has a name that is not UTF-8` | Save the file as UTF-8, or rename it |
| `holds a NUL character` | Take the character out: no program can be started with it |
| `… is not the name of a tool`, `a skill`, `an MCP server` or `a variable` | One name for each entry. Tools and variables begin with a letter or `_`; a skill has at most 64 letters, digits, `.`, `_` and `-` and does not begin with `.` or `-`, a server only letters, digits, `_` and `-` |
| `… does not exist` | The step, file or skill is not in the repository |
| `reaches outside the step's folder` | Copy the file into the folder. Links, `..` and absolute paths are refused |
| `… cannot be skipped`, `skip needs a reason`, `replace and skip contradict each other` | See [The actions](#the-actions) |
| `a … cannot state …` | That kind of step does not know this key; see the table of kinds |
| `a review cannot have the editing tool …` | Take the tool out: a reviewer changes nothing |
| `the project has not set up the MCP server …` | Add the server to `.mcp.json` of the harness repository |
| `the MCP server … must be an object with command or url` | Correct its entry in `.mcp.json` |
| `mcp does not name the server of the tool …` | Add the server to `mcp` of the step, or take the tool out |
| `a worker has no variable …` | Set the variable for the project's workers. Only a start says this, and only where each worker has a pod of its own |
| `replaces the worker's instructions, …` | Remove the first line of `worker.md`, or `flow.toml` |
| `unknown placeholder`, `a placeholder is not closed` | `worker.md` knows `{{project}}`, `{{task}}` and `{{fix_rule}}`; `{{fix_rule}}` needs a `micold-flow.pyz` of a release after 0.19.0 |
| `minutes must be …` | A whole number from 1 to 120, on a step of `hand-off` to 30 |
| `is larger than …`, `at most …` | A file may have 256 KiB, a flow 200 files and 1 MiB. The texts of the steps that run as an agent may have 120 KiB together, and `worker.md` with the list of steps 96 KiB |
