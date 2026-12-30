# Coordinators

A coordinator is an agent session that plans and supervises work in the projects you select for it. You
give it goals, it creates tasks, starts workers and reports what needs you. It writes no code itself.

## Create one

The app opens on the **coordinator desk**.

1. Press **New coordinator**, give it a name and tick its projects.
2. It starts in a pod of its own (in the local stack). Give it a goal in **Chat**.

The top bar holds **Chat**, **Board** and **Workers**. Its **⋮** menu has **Token use**, **Edit projects
and models**, **Remove** and restart or end of the session. The **details** button (ⓘ) shows the models it and
its workers use.

## Projects and repositories

**Settings › Projects** shows each project. A project has one or more repositories; one is marked
**Harness** and holds the project's [flow](project-flows.md). Add or remove repositories there. A project
also holds its GitHub token, its git author and its **Implementation rules** (how its tasks are to be done).

The coordinator reads and writes the issues of its projects ("add issue 1737 to the queue", "report this
as an issue"). The first time it writes to a repository, you confirm the exact text.

## The board

Each worker has its own pod. A task moves through these columns:

| Column | What happens there |
|---|---|
| **To do** | The task waits until the coordinator starts it. |
| **Plan** | The worker reads the code and records a plan. |
| **Implement** | The worker changes the code and opens a pull request. |
| **CI** | The checks of the pull request run. |
| **Review and ship** | Checks are green. The task waits for approval and merge. |
| **Done** | Merged, or ended as failed, cancelled or rejected. |

A task's actions are in the **⋮** menu of its card:

- **Put on hold** stops the worker and keeps its files. **Resume** continues.
- **Run first** gives the task the next free place.
- **Fix automatically** lets the worker fix failed checks and merge conflicts without asking. The default is
  set in the coordinator's details.

**Approval.** By default you approve each pull request before it merges. You can ask for changes (with a
note) or reject. A new commit cancels an approval. The merge only happens while every check is green.

**After the merge** the worker checks the acceptance lines on the default branch, comments on the issue and
closes it.

## Needs you

**Needs you** lists what waits for your answer: questions, proposals to change how a project's workers run
(for example more memory), and tasks that wait for your approval or review too long.

## Memory and removal

The coordinator keeps notes in its state area (`memory.md`, `decisions.md`, `notes/`), so it remembers
decisions after a restart. **Remove** stops it, deletes its pod and its state.
