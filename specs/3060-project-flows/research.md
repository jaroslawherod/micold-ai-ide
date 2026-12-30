# Research: Other projects can use the flow

Each entry: the decision, why, and what was rejected. Facts were checked at 1817bc0 plus this branch.
"Probe" means the runs described in R2, made with the real Claude Code 2.1.358, the version both images pin.

## R1. One Python program combines and checks (concern 4)

**Decision.** The program `micold-flow` in `flow/` of this repository, Python 3.11 or later with the
standard library only (`tomllib`), is the only implementation of the rules for a project's files. The
orchestrator runs it at a start, a developer and a project's CI run it as a command, and the worker runs it
to carry out the steps. The orchestrator, daemon and client stay Rust and TypeScript: Rust reads GitHub,
stores the result, refuses the start, launches the worker and drives the hand-off.

**Why.** The owner decided Python with TOML and no extra packages. One program gives FR-024 its "same rules
and same text" without a second implementation to keep equal. The program is no part of Micold's core: it
must work in a repository that never saw Micold, and M4 of the epic runs the flow without the board.

**Conflict with Principle V** ("core logic, daemons and the orchestrator MUST be implemented in Rust").
Recorded as a justified exception in plan.md, *Complexity Tracking*. Its limits: the program holds the rules
of the file format and nothing else; it keeps no state of Micold's, opens no socket, runs no command of a
project at a start, and hands Rust one typed JSON document ([contracts/bundle.md](contracts/bundle.md)).

**Rejected.** *Rust in `micold-core` with a second binary*: meets Principle V to the letter and gives spans
from `toml` for free, but every project's CI would need a Micold binary for its platform, the framework
could not be used or tested by itself, and it overrides the owner's decision. *Rust for the start
and Python for the command*: two implementations of one rule set. *Checking in the worker*: the refusal must
come before a worker starts (FR-020).

**Consequences.**
- The orchestrator image needs Python. Its last stage moves from `gcr.io/distroless/cc-debian12:nonroot` to
  `gcr.io/distroless/python3-debian12:nonroot` (exists; built on the cc image; Python 3.11), pinned by digest. Debian 12 and not a newer one, to match the other
  stages and the builder.
- `tomllib` gives a line for a syntax error but none for a value. The program has a small index from table
  and key to line, made by a scan that knows strings and comments. A key written inline gets the line of the
  statement that holds it.
- The orchestrator runs it with `python3 -I`, an empty environment, a temporary directory that holds only the
  fetched files, a limit of 3 s and of 256 MiB of memory. A run that fails in any other way than with its
  documented answers is a refusal *could not be checked*, never the light preset.

## R2. How the framework and the frozen steps reach a session (concerns 2 and 3)

**Probe.** A throwaway home directory, a worktree whose branch holds `.claude/agents/flow-review.md` and
`.claude/skills/lint/`, and a local server in place of the Anthropic API that records each request.

| Question | Seen |
|---|---|
| Does a read-only folder named by `CLAUDE_CODE_PLUGIN_SEED_DIR`, in the seed layout, load a plugin with no network? | Yes, with `enabledPlugins` in `--settings`. **But** in the first session of a fresh home directory the plugin was listed and its skill was not; from the second session on it was there |
| Does the same folder load with `--plugin-dir <seed>/cache/micold/micold-flow/<version>`? | Yes, with its skill, in the first session too |
| Does an agent given with `--agents` win over one of the same name on the branch? | Yes. The request of the reviewer held the frozen instructions. Without the flag the branch's agent ran (the control) |
| Does it run with exactly the model, effort and tools given? | Yes: the request named the given model, `effort: low`, and just the two tools |
| Can it have an MCP server? | Yes, both with the definition inline in the agent and by the name of a server given with `--mcp-config` |
| Can it preload a frozen skill beside a branch's skill of the same name? | Yes. A plugin's skill has its plugin's name in front (`task-flow:lint`), so the branch cannot replace it; the request held the frozen text only |

**Decision.**
1. Both images hold the framework in the seed layout at `/opt/micold-flow/seed`, owned by root and read-only,
   and set `CLAUDE_CODE_PLUGIN_SEED_DIR`, so that a person's own session can enable the plugin. A worker is
   started with `--plugin-dir` on the plugin's folder in it, because a fresh worker pod is exactly the case
   where the seed alone misses the skill. This keeps the owner's seed folder and does not depend on the gap.
2. The daemon writes the stored flow of the task to a folder outside every worktree and starts the CLI with
   `--plugin-dir <folder>` (skills, as plugin `task-flow`), `--agents <json>` (each step that runs as a fresh
   agent), and `--mcp-config <file>` (the MCP servers the steps name, as the default branch defines them,
   renamed `flow_<name>` so that a server of the branch cannot take their place).
3. Scripts and rubrics are read from that folder. It is written again at each launch, its files are read-only,
   and the runner compares a step's files with the digest in the manifest before it runs it.

**Proven in M1a, in CI:** the same with a worker's own launch arguments, in both daemon images, in a fresh and in a resumed
session; and that the orchestrator's image starts its program and Python. `scripts/checks/flow-plugin-smoke.sh --images` succeeded in the job *e2e images, built once (linux)*, step
*The flow framework in the orchestrator's and both daemon images*, run 52163371354 on commit 92d11c8dd.

**Rejected.** *Settings of the repository*: they install no plugin, and a branch can edit them.
*Agents as files of a plugin*: Claude Code ignores `mcpServers` in a plugin's agents. *Copying the frozen
files over the worktree*: dirties the branch, and the worker edits them.

## R3. Where the framework lives, and how other projects get it (concern 1, FR-027)

**Decision: in this repository (the owner's answer).** The folder is `flow/`, at the top level: the one source of the
program, the default steps, the presets, the plugin and the action. Nothing is vendored or synchronised. Images,
tests and the released file are built from the `flow/` of their own commit, so the commit is the pin. The licence is
this repository's, Apache-2.0; the released file holds `LICENSE`.

**Version.** Two numbers:
- The **major** of the file format, which `framework` in `flow.toml` names: a constant in the program, 1.
- The **release**: the application's version, in `flow/.claude-plugin/plugin.json`. release-please writes it as it
  writes `Cargo.toml` and `Chart.yaml` (`extra-files`, type `json`, `$.version`). It names the plugin's folder in
  the seed layout. The daemon of the same commit knows it as its own version. A shell test holds the two equal.

**How another project gets it.** This repository is public, so both ways need no access:
- *The file.* The job `flow-file` of `release.yml` packs `flow/` into `micold-flow.pyz` (a Python zip application
  with the default steps inside) and attaches it to the release while that is a draft. A developer loads
  `releases/latest/download/micold-flow.pyz` or that of one tag.
- *The action.* `flow/action.yml` is a composite action that runs `check` from its own folder:
  `uses: jaroslawherod/micold-ai-ide/flow@micold-ai-ide-v<version>`. The tag exists already for each release.

**Why it cannot disturb the application's releases** (checked in the workflows):

| Part | Today | With `flow/` |
|---|---|---|
| release-please | one package, component `micold-ai-ide`, finds its last release by the tag `micold-ai-ide-v*` | same one package; `flow/` gets no component and no tag |
| `publish` in `release.yml` | makes the release `--latest`; it is unchangeable afterwards | the new asset is on the draft before that. `release_publishes_complete_sets.rs` fails when a job that uploads is not in `needs` of `publish` |
| `pages.yml` | takes the newest release (`gh release view`) and reads the version from its tag | no other release exists that could be the newest |
| Image tags | the version of the tag | same |

**What it costs, and the answer.** GitHub loads an action as an archive of the whole repository: 204 MB today, of which
all but 23 MB are pictures under `specs/` (measured with `git archive`). `specs/**/*.png export-ignore` in
`.gitattributes` leaves them out of archives; checkouts and clones keep them, and no script or workflow here reads an
archive. GitHub's own archive honours it. Measured on 2026-12-27 with the API's `tarball` and `zipball`, which are what an action is
loaded from: `main` 204.2 MB, the pushed branch (ddf269714) 23.3 MB and 29.0 MB as zip. So the guide shows the action, and the
file for any other CI: one download of 0.1 MB.

**No real reason for a second repository was found.** Looked at: the size of the action (above), releases (above),
access (public), the licence (same), the language (a folder of its own, no Rust or pnpm member), and the plugin for
people without Micold. The last belongs to M4 of the epic: a marketplace file at the root can name a plugin in a
subfolder.

**Rejected.**
*A repository of its own with a vendored release here*: the design until now. Two places for each change, a digest check
and a renewal script to keep them equal, and two releases for one fix.
*Tags or releases of its own (`flow-v1`)*: a second release could become the newest one that the site and
`releases/latest` take, and a second release-please component would need its own rules. *A moving tag `v1`*: needs a job
that rewrites tags, and a project's CI would change without a commit.
*Under `packaging/`*: holds the build files of images (constitution IX); this is a product for other projects as well.
*A package on PyPI*: one more account and release path; the single file needs none.

## R4. Reading the default branch at a start (FR-014, FR-023, SC-008)

**Decision.** The orchestrator reads through GitHub's REST API with the project's token, by the sender it
already uses (`GhRest`, `trackers/github_writes.rs`): the default branch, its head commit, then the trees of
that commit down to `.micold` and `.claude/skills`, then the blobs of `.micold/flow/**`,
`.micold/prompts/worker.md`, `.mcp.json` and of the skills that steps name, at most eight at once. The branch's head
is read at every start; a tree or a blob that was read before is not asked for again, since what stands under an id
never changes (kept in memory up to 8 MiB, #3228). So a start that GitHub's slowness refused gets further the next
time. All requests share their connections, and in a pod the default branch is the one the access check's answer
named. A refused start logs how long each phase took. A tree entry
that is a link or a submodule is passed on as such, and the check refuses it. In the same 10 s it reads the
issue's labels and the default branch of each repository that has none of its own set in the project. A worker with a
pod is answered within 8 s, so there GitHub has 5 s, and the check and the place in the cluster keep 1 s and 2 s. A
read follows GitHub to a renamed or transferred repository, and takes the token to no other host. It does not follow
an issue that was transferred: the number of the repository it is sent to has to be that of its own. SC-008's
5 s is measured in the e2e test against the fake GitHub.

`reads_fast_path` (`coordination/queue.rs`) becomes this one read of the labels: it runs before `admit`, since the
fast path decides the column whose place is taken, and hands on the labels with the answer. A failed read no longer
means "starts in Plan": the judge refuses the start with it, after the board's own rules had their say.

Any answer but 200, or a 404 for `.micold` in a tree that was read, is *could not be read*. A harness repository
that is not on GitHub cannot be read and is refused with that reason: the framework assumes GitHub (FR-012),
and FR-023 allows the light preset only for a branch that was read.

**Rejected.** *The recursive tree of the repository*: GitHub cuts it short in large repositories. *A tarball*:
loads the whole repository. *A daemon's clone*: may be old, and a worker's pod has none before it starts.

## R5. When the flow is fixed, and where it is kept (FR-015, FR-016)

**Decision.** The files are read and checked in the judge that `start_task::admit` calls before a place is
taken, after the access check. It answers with the bundle and the task context
([contracts/bundle.md](contracts/bundle.md)). Both are written to a new table `task_flows`, one row for each task,
in the board transaction of `claim`. A new start replaces the row; nothing else writes it. The daemon gets it
over the link before the session starts and keeps a copy on its volume; the orchestrator sends it again when
the daemon does not have that digest.

**Both ways through `admit`.** Today `admit` has a second way: when the rules refuse the start as the board
stands, it calls `claim` for the answer, and when the board moved in between it judges a task that is claimed
already. There the task would be in Plan without a flow. So `claim` takes what the judge answered, and without it
it only says no: when the rules would allow the start it writes nothing and answers `Unjudged`, and `admit` then
judges and claims again, as on the first way. The judge so always comes before the claim, no place is held while
GitHub is read, and `unclaim` after a failed judge goes away. An O test moves the board between the two looks (a
place becomes free) and finds the row with the claimed task, and with mistakes in the files a task still in To do.

**A newer framework.** The stored bundle stays as it is; what reads it may be newer. Each release reads every
earlier format of its major ([contracts/bundle.md](contracts/bundle.md), *Formats*).

**Why.** Judge first, claim second is the order #2816 made for the same reason: GitHub may be slow and no place
is held meanwhile. A row in PostgreSQL or SQLite survives a lost pod and a restart of the orchestrator.

**Rejected.** *Claim, then judge, and undo a failure*: a task without its flow is visible meanwhile, and a stop
of the orchestrator in between leaves it so. *Converting stored bundles*: one more thing that can change a running task.
*Storing only the commit*: the framework's version and default steps would then not be fixed, and
a rewritten branch would lose the commit. *A file on the daemon's volume only*: gone with the pod.

## R6. Who decides the next step in the worker (FR-002 to FR-009)

**Decision.** The runner, `micold-flow next|run|done|verdict|report`
([contracts/runner.md](contracts/runner.md)). It evaluates the conditions, counts attempts, runs command
steps with their time limit and environment, compares the worktrees before and after a review, and sends the
worker back to `check` when the commit changed after the review. Its journal is a file beside the frozen flow.
The worker's system prompt holds a short table of the actions and the rule "ask `micold-flow next`"; the text of
a step is read when its turn comes.

**Why.** Order, three attempts, "same commit" and "nothing changed" are decisions a program makes the same way
each time, and a scripted model can drive it in a test. A long prompt would also pass Linux's limit of 128 KiB
for one argument. The texts that must be arguments have a limit in the check (contracts/flow-files.md, *Limits*).

**Rejected.** *Instructions only*: attempts and conditions would rest on the model's memory, and compaction
loses it. *The orchestrator as the runner*: that is M2 of the epic (steps on the card, required steps).

The runner is no proof against a worker that lies about a step; the spec puts that out of scope.

## R7. An issue that is not ready (FR-013)

**Decision.** A new worker tool `report_not_ready(missing)`. Its use case moves the item to TODO with a new
`MoveCause::NotReady`, closes the unit, keeps the reason in the task's `flow_refusal`, sets `auto_start_held`
as for a failed start (`queue_store::set_held`) and ends the **First** mark. No attempt is counted, since only
`RejectTodo` counts one.

**Rejected.** *`report_plan_invalid`*: keeps the unit and its place in Plan. *`report_done(failed)`*: ends the task.

## R8. The hand-off (FR-028 to FR-033)

**Decision.** A step function `micold_core::coordination::hand_off::step` over
`due → running → ended | given_up`, stored in a table `task_hand_offs`, driven by the look at the sessions
(`board_sessions.rs`). `clear_away` in `merge_gate.rs` and `unclosed` in `board_sessions.rs` leave out a unit
whose hand-off is open; `Loaded::wants_session` is true for it. So resuming, waiting for room and delivering
messages are the paths of today. Two rules are the hand-off's own, since a worker of an open task may try for ever
and a hand-off may not: a start that failed counts as a try, so the try after it makes a new session at once (after any other
failed try the same conversation is resumed) instead of after three failed resumes (`RESUME_TRIES`), and waiting for the session has a limit that stands still only
while there is no room (data-model.md, `task_hand_offs`). The worker ends it with a new tool `report_hand_off(outcome, body)`; the
runtime then reads the issue itself and tells the coordinator when it is open. Limits: 30 minutes for a try,
counted from the delivered prompt; two tries.

A task without a stored flow (started before the upgrade) gets no hand-off and closes as today.

**Rejected.** *Keeping the item open until the hand-off ended*: it would hold back tasks that come after it
(FR-030). *Trusting the worker's word on the issue*: a replaced `hand-off` may leave it open (FR-029).

## R9. A message after the hand-off (FR-034, #2947)

**Decision: refuse with a reason (the owner's answer).** One pure function,
`hand_off::message_to_finished(state) -> Deliver | Refuse(reason)`, is asked by `send_session_input` and by each
other path that stores a message for a worker. The refusal has the code `task_finished` and says that a new
task is the way on.

**Rejected.** *Reopen the task*: the pull request is merged and the pod usually gone, and tasks that came after
it have started. *Store it as today*: nobody ever reads it.

## R10. A session a person started by hand (FR-035)

**Decision.** A field `person_since` on the unit. The web entry point that starts a session of a unit whose
task is finished sets it and clears `Parking`. It is cleared when the person stops the session or its CLI
exits, not when a pod is lost. While it is set, the stop of finished workers and the removal of the pod in
`worker_pods.rs` leave the unit alone.

**Rejected.** *Telling hand-started sessions by the missing parked mark alone*: the mark also goes when the
runtime resumes a worker.

## R11. What the worker is told (FR-017 to FR-019)

**Decision.** `prompts/worker.md` keeps what the runtime needs (tools, phases and their reports, questions,
approval, credentials, holds, full context) and loses the text that actions now carry: in M4 its *Handoff* section, now
how to plan and build. The combined flow's table and the project's addition follow it. For a task with a stored
flow the daemon reads no file of the worktree, and `first_prompt` leaves out its PLAN paragraph, except when the
project's `worker.md` replaces the runtime's: that worker has no list of steps that says it. The text of
today stays as `prompts/worker_before_flows.md`, used only for a worker task without a stored flow, and is
removed in a follow-up once no such task can be left.

This repository gets `.micold/prompts/worker.md` with the replace marker and today's text in M3b, before
M3 is merged and turns flows on. Its *Handoff* section goes in M4, with the hand-off that takes it over. `role_prompt_contract.rs`
reads the file too, so that it names real tools only.

## R12. End-to-end tests

**Decision.** Two layers, as the constitution splits them.
- *Real sockets, each pull request*: `crates/micold-orchestrator/tests/orchestrator/flow_*.rs` on the `Stand` of
  `worker_pods.rs`: the real orchestrator, a real daemon, `flow/` of the checkout, a fake GitHub. In place of
  `claude` runs a scripted worker that reads its launch arguments and calls the real runner and tools.
- *The real `claude`*: the script `scripts/checks/flow-plugin-smoke.sh` runs the CLI of each image against a
  recording model server (R2's probe as a script) in the image job, and the kind suite `workers` takes the non-Rust
  project through a real pod. The model server there is a new test binary `micold-fake-model` of `micold-e2e`,
  built and installed as `micold-fake-github` is. So the stand-in hides no missing CLI and no changed flag (Principle I).

**Rejected.** *Everything on kind*: minutes for each case, and only the image and the launch need a cluster.
*A real model*: costs money, needs a secret and is not repeatable.

## R13. A command that takes longer than the shell tool (FR-003)

**Probe** (Claude Code 2.1.358, the recording model server of R2):

| Question | Seen |
|---|---|
| What happens at the limit of a shell call? | The command is moved to the background, and by the tool's answer it is stopped after 10 minutes there. By the tool's description a call may ask for at most 10 minutes |
| Does `BASH_MAX_TIMEOUT_MS` raise it? | Yes: with 1,800,000 the tool offers "max 1800000" |
| Can the branch undo that? | Yes when it is a variable of the process: `env` in the branch's `.claude/settings.json` wins. No when it stands in `env` of the file given with `--settings`: that wins over the branch |
| Does a command that detached itself outlive the CLI? | With `setsid` alone no: it was ended with the CLI. With a second fork yes |

**Decision.** The daemon raises the limit through its settings file, and the worker makes one call that stays until
the command ended ([contracts/runner.md](contracts/runner.md), *Long commands*). `minutes` is at most 120.

**Tests.** F: `minutes` 121 is a mistake, and 11 gives a call with `timeout` 690,000; a `run` that was ended from
outside is answered with `cut off`. C: the value computed for no command step, for 5 and for 45 minutes. I: with
the settings file of the daemon and a branch that sets the variable to 5,000, a command of 3 minutes in a call
that asks for 11 minutes ends by itself, and the tool offers the raised limit.

**Rejected.** *A detached command and a call that asks again and again*: each question is a turn of the model, and a
command that outlives its session keeps writing into the worktree. *A variable of the process*: the branch wins.
*A higher default for every call*: a hanging command of the worker's own would hold it for as long.
