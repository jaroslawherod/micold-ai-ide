# Coordinators

A coordinator is an AI session that runs a team of workers for you. You tell it what you want. It splits the
work into tasks, starts workers, answers what it can and asks you the rest. It writes no code and never
merges without your approval.

Open the web client at the address your administrator gave you (or your own [local install](../admin-guide/local.md)) and
sign in. It opens on the coordinator desk.

## Before the first one

The coordinator works on **projects**. Add one with **All sessions → Add project** (a GitHub URL, or a path
the daemon already has). Then check it under **Settings › Projects**:

- a **GitHub token** (kept under **Settings › Tokens**) and a **Git author**, so workers can push and commit;
- **Implementation rules**: how tasks are to be done. Workers and coordinators get them.

## Create one

1. Press **New coordinator**.
2. Give it a **Name** and tick the **Projects it may use**.
3. Optionally choose model and effort for the coordinator and for its **Workers**.
4. Press **Create**.

The desk has **Chat**, **Board** and **Workers**, and beside them **Needs you**, which holds only what waits for
you. All the workers are in **Workers**; the queue is the board's **To do** column and **Queue** in the
coordinator's **⋮** menu. On a narrow screen **Needs you** is in that menu too.

Open a worker and the side column shows the **Steps** of its task and its **Recent actions** instead. On a narrow
screen, press **Steps and recent actions** above the worker's session.

## Tell it what you want

Write in **Chat**, as to a colleague. Say what the result must be, and what is out of scope.

- "Add issues 17 and 21 to the queue and start them."
- "Report that the export times out as an issue, then fix it."
- "Do the database change first; the page comes after it."
- "Put the export task on hold."

The chat has the same [message box](sessions.md#the-message-box) as a session: model, effort, mode and attachments.

It makes a **task** for each piece of work: a project, a title and a brief. A new task waits in **To do**
until the coordinator starts it. Each running task has its own **worker**, with its own pod and branch.

The coordinator can read, file and comment on your projects' GitHub issues. Its first write to a repository
asks you.

A worker plans, changes the code, opens a pull request and fixes what the checks find, in the steps of the
project's [flow](project-flows.md). Watch it under **Workers**, or follow the [board](board.md).

A pull request is accepted only after the flow's check and review passed for its commit. Until then the card says
**Not accepted** and names the missing steps; the worker runs them and reports again. **⋮ → Steps** lists them all.

## Answer it

**Needs you** lists what waits for you. **Allow notifications** tells you when something new arrives.

| Card | What to do |
|---|---|
| A question | Pick an answer, or **Answer in your own words** and **Send answer** |
| **Let the worker fix …?** (failed checks or a conflict) | **Go on** or **Leave it** |
| A change to worker settings (memory, CPU, model, script ...) | **Confirm** or **Decline** (a note goes with a decline) |
| A task long in review | **Open the Board** and decide there |

Answer these on the card. A reply in chat does not count for a fix or a settings change.

## Approve the work

A green pull request waits in **Review and ship**. In the card's **⋮** menu on the board:

- **Approve**: merges the commits shown, once checks are green and GitHub allows it. Only an owner can. A new
  commit needs a new approval.
- **Ask for changes**: write a note; the task goes back to **Implement**.
- **Reject**: closes the pull request; end the task or put it back in **To do**.

A project (**Settings › Projects**) or a coordinator (**⋮ → This coordinator's settings**) can be set to merge
without approval. The coordinator's **Approval before a merge** goes first; on **Default** each project's setting
holds, and where nobody set one, approval is required. The view and the board say where the value comes from.
A project's card in **Settings › Projects** says whether its value is the global default or set for the project.

- Only an owner changes it, and only an owner adds a project to a coordinator set to **Not required**.
- A change that lets merges go without approval asks you to confirm and lists what it reaches.
- It holds from the next merge. Switching back to **Required** also stops an automatic merge not yet sent to
  GitHub; a merge you approved still goes out.
- No agent can change it.
- **⋮ → Settings** on a task's card sets **Required**, **Not required** or **Default** for that task, before the
  coordinator's and the project's value.
- **Not required** holds for that task only. If the task later reports a pull request that a task needing approval
  also reported, it shows **Required** again until an owner chooses **Not required** once more.
- **Required** set on a task also holds for linked tasks (same issue or a common pull request), even after it ends.
  An owner lifts it with **Default** at any task that shows it. A new task that names neither the issue nor an earlier
  task's pull request is not linked; **Required** on the coordinator covers that.

## After the merge

A merged task is not **Done** yet. It waits in **Handoff**, taking no place in a column, while its worker checks
the result, closes the issue and reports. The card shows whether all pull requests are merged, whether changes
are still needed and whether the issue is closed. With changes needed the task goes back to **Implement**. A task
whose worker could not report is **Done**, *without a handoff report*. A task without a pull request passes
through Handoff too.

## Models and settings

| What | Where |
|---|---|
| Approval before a merge, for one coordinator | **⋮ → This coordinator's settings**; per task, **⋮ → Settings** on its card |
| Model and effort of this coordinator and its new workers | **⋮ → This coordinator's settings** |
| Which projects this coordinator has | **⋮ → Edit projects** |
| Global default models | **Settings › All coordinators** |
| Fix failed checks and conflicts without asking | **⋮ → This coordinator's settings**; per task, **⋮ → Settings** on its card |
| Memory, CPU, start-up script, extra instructions of a project's workers | Ask the coordinator, or see **Worker settings** in the project's settings, where you can **Revert** a change |
| Board limits, and a project's approval | **Settings › Projects** |

Under a value the app says where it comes from: **Global default**, **Inherited** from a project or a coordinator,
or **Overridden** here. An override that has an editable default links to it.

## A worker that waits for room

A larger memory or CPU value applies when a worker's pod is next made. When the cluster has no room for that pod, the
worker waits, and its row in **Workers** shows the size it waits for and the one it had. Its files are kept.

**Go on with …** on that row starts it now with its last size. The larger value stays and applies to its next pod.
Only an owner or operator can choose this, not a viewer; nothing falls back to the smaller size by itself. The choice is not offered when the last
size is not known.

### Before you confirm a larger size

An open proposal that raises the memory or processor of a project's workers says whether the cluster has room for it
now. The answer is asked again every minute, reserves nothing, and never stops you from confirming or declining.

| The card says | It means |
|---|---|
| There is room | The nodes and every quota that applies are known to have room, for now. With the rights the installation has today this answer does not appear. |
| No room | A worker would wait for room after you confirm. The card says when a worker starts again for the proposal; that one can go on at its last size. |
| Not known | What the installation may read does not show it either way. |

When workers would start again for the proposal, the answer is about all of them together; otherwise it is about one
more worker.

## Its memory

The coordinator writes notes and decisions, and reads them again after a restart. Read or edit them under
**⋮ → Memory and decisions**.

**⋮ → Remove coordinator** stops the coordinator and deletes it. It first names any unsaved work that would be lost.
**⋮ → Coordinator token use** shows what it cost, over all its sessions. **Session token use** is the open session alone.
