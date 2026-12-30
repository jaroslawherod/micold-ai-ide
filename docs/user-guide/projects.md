# Projects and their repositories

A project in the orchestrator's registry is a named set of one or more repositories. Tasks and
workers name a project; a worker's workspace holds one worktree of each of the project's
repositories. Settings › **Projects** shows each project as a card; its **Repositories** group lists
them.

## The repository list

Each repository shows its label, its URL and, on one of them, the **Harness** mark. The label is
the URL's last segment without `.git`, in lower case; a clash in the same project gets `-2`, `-3`,
and a label is never renumbered. A project migrated from a release before repositories has one
repository, the one it had; a project that had no URL keeps one repository without a URL, labelled
by the project's identity, reachable only on a daemon that already holds it.

**Add repository** takes a URL. Adding clones nothing: a worker's workspace clones it when it needs
it. Remove a repository with its **Remove repository** button and confirm. Every open window shows a
change within a few seconds, without a reload.

The orchestrator refuses, in words, and changes nothing when:

| case | answer |
|---|---|
| the URL is not a repository URL | `invalid_repository_url` |
| the project already has that repository | `duplicate_repository` |
| another project has that repository | `repository_in_use` |
| the repository is no longer in the project | `unknown_repository` |
| it is the project's last repository | `last_repository` |
| it is the harness; make another one the harness first | `harness_repository` |
| the project is not in the registry | `unknown_project` |
| you are a viewer | `forbidden` |

## The harness repository

One repository of each project is its harness: the first one added, or the one you pick with
**Make … the harness**. Its `.claude/settings.json`, hooks, `.mcp.json`, root `CLAUDE.md` and skills
apply to the whole workspace; the other repositories add their own `CLAUDE.md` and skills, and their
deny rules stay in force under their own folder. The orchestrator's own managed settings come
first. The **Warnings** list under the repositories names skill clashes and files that could not be
read; it fills when a worker starts in a workspace and shows the newest first.

### A workspace of several repositories

A project with more than one repository gives each worker one workspace: a folder holding one
worktree per repository, named by the repository's label, with the worker's single session started
in the folder. A session is still one per workspace, not one per repository: that is the one
deviation from "one session per worktree". All the worktrees are made or none is: when one
repository cannot be reached, nothing is left behind and the refusal (`no_capacity`) names that
repository, never a host.

Precedence, highest first: the orchestrator's managed settings; deny rules of a repository's own
`.claude/settings.json`, which hold only inside `./<label>/`; then the harness's settings, hooks,
`.mcp.json`, `CLAUDE.md` and skills. A harness allow never loosens a managed rule or a repository's
deny. A skill of the same name in two places is listed once, the harness's, and the settings page
warns of the clash, naming the skill and both repositories.

A hook of the harness runs with its working directory and `$CLAUDE_PROJECT_DIR` both set to the
harness worktree; the `cwd` in the hook's input is the workspace folder. The harness and the
repository list are read once when the worker starts: changing the harness later applies to the
next worker only, and a running worker keeps the one it began with.

A viewer sees the list and no control that changes it.

## GitHub access and Git author

A coordinator starts a worker only on a project that has a usable GitHub token and a Git author
([What a worker needs](coordinators.md#what-a-worker-needs)). Both are groups of the project's card:

- **GitHub token** maps one of the orchestrator's tokens to the project. With **None**, the
  project uses the only token declared for its repository's owner; two of them are ambiguous, so map
  one. You add tokens under Settings › **Tokens**
  ([GitHub tokens of the orchestrator](orchestrator-mode.md#github-tokens-of-the-orchestrator)).
- **Git author** is the name and email its workers commit as; both must be filled in. Without it a
  worker commits as its daemon's author, if a daemon has one
  ([Git author of a session](daemon-configuration.md#git-author-of-a-session)).

The token must be able to push. Before each start the orchestrator asks GitHub what may be done in
the repository with it. For a **fine-grained token** GitHub can answer with your own role in the
repository instead of what the token allows, so a token with read-only *Contents* can pass this
check and fail at the first push. Give the token *Contents: Read and write*, and *Pull requests:
Read and write* for a worker that opens one.

What each setting is needed for:

| To | GitHub token | Git author |
|---|---|---|
| start a worker (`start_task`, a coordinator's `create_worktree`) | yes, one that can push | yes |
| let a coordinator list and read issues | yes: *Issues: Read-only* | no |
| let a coordinator file and comment on issues | yes: *Issues: Read and write* | no |
| tell a coordinator that [CI fails on the default branch](coordinators.md#ci-on-the-default-branch) | yes: *Actions: Read-only* and *Metadata: Read-only* | no |

A coordinator never holds the token
([Reading and writing GitHub issues](coordinators.md#reading-and-writing-github-issues)).

## The limits of a project's board

**Board limits** in a project's settings card sets how many tasks each phase of its
[board](coordinators.md#board) may hold, and a few rules. An empty field uses the default of your
installation; the text under the field says which value holds now, and **Use the default** empties
it. Save with the group's own button: the new values hold at once, in every open window.

| Field | Default | Range |
|---|---|---|
| Items in Plan, Implement, CI, Review and ship | 3, 2, 6, 10 | 1 to 100 |
| Issue label that skips Plan | `fast-path` | at most 50 characters |
| A pull request without checks | waits | *Counts as green* or *Waits* |
| Returning items over the limit of Implement | 1 | 0 to 10 |
| Failed checks before you are asked | 3 | 1 to 20 |
| Hours in review before a reminder | 24 | 1 to 720 |

A task whose checks fail goes back to **Implement**, and may stand over that limit by the number of
returning items. A task that waits longer in **Review and ship** than the hours in review is told to
its coordinator once and stands under [Needs you](coordinators.md#needs-you). Whether a merge needs the
owner's approval is set in the same place, by an owner only:
[Approval and merge](coordinators.md#approval-and-merge). That value is the fallback: it holds where a
coordinator has [no setting of its own](coordinators.md#settings-of-a-coordinator-and-of-a-task).

A limit below what a phase holds stops nothing: the phase shows **Over the limit** and takes no new
task until there is room. A value outside its range is refused and nothing is saved. A viewer cannot
change the limits, and no agent has a tool for it. The operator sets the installation's defaults and
the limit over all projects in the
[configuration file](daemon-configuration.md#kanban).

## How a project's workers run

**Worker settings** in a project's settings card shows what the next worker of this project starts with: its memory
limit, memory request, processor limit, model and effort, and, once a change gave it one, its start-up script, its variables and what is added to
the harness ([what these are](coordinators.md#a-start-up-script-and-variables)). Under each value stands where it comes from: the administrator's template, the AI
CLI, a change that was confirmed for this project, or a change made in the cluster. For the memory and the processor it also shows
the smallest and largest value that the administrator allows. A text is named by its length; **Show the text** opens it.

**Memory limit** is the most that a worker may use: above it, it is killed. **Memory request** is what the cluster keeps free
for it, so it says how many workers find room. While nobody set a request, it says *The same as the limit* and changes with the limit.

**Processor limit** is the most that a worker may use: above it, it is slowed down. The processor request is not shown: the
administrator's [template](daemon-templates.md#a-projects-own-values) sets it.

Under the start-up script stands how it ran last, in the newest worker that has it: whether it ended well, after how long, and the
end of its output.

| Mark | Means |
|---|---|
| *Above the limit* | a user confirmed this value above the administrator's largest one, and it is used |
| *Cut to the limit* | the project's value is outside the limits; the nearest one is used |
| *Cut to the memory limit* | the memory request is larger than the memory limit in force, for instance since the limit was reverted; the limit is used for both. The request is used again once the limit allows it |
| *Not in effect* | the project's value is not used; the line under it says why, for instance because the project's repository has a skill or a variable of the same name |

You cannot type a value here. A coordinator [proposes a change](coordinators.md#when-a-worker-needs-more) and an owner or
operator confirms it.

**Changes** lists every change, the newest first: the setting, the old and the new value, the coordinator that proposed it, who
confirmed it, the reason and the time. The memory limit and the memory request have entries of their own, and a request that was not there before is *none of its own*. **Show the texts** opens a script or another text as it was before and after the change. The list is kept as long as the project. **Revert** stands at a change whose
value is still in force. It puts the value before it back at once, with no further question, and the revert is listed as a change
too. The next worker gets the earlier value; running workers keep what they have. An older change cannot be reverted:
its value is no longer in force.

Everyone can read this, a viewer too; only owners and operators can revert. A change made in another window shows
without a reload.
