# Coordinators and their state area

A coordinator is an agent session that plans and supervises work across the projects you select for
it. You create one with a name and a project selection (`create_coordinator`) and change the
selection later (`set_coordinator_projects`); both are owner or operator requests on the
orchestrator's client API (`/api/ws`). No agent session can call them.

This page covers where a coordinator's session runs and what it keeps. Where the orchestrator
provisions daemons through the `crd` backend ([Daemon templates](daemon-templates.md)), a created
coordinator gets a daemon pod of its own (below), and so does each of its workers ([A pod for each
worker](#a-pod-for-each-worker)); otherwise you choose the daemon.

## A daemon of its own

On a release whose provisioner uses the `crd` backend, `create_coordinator` also starts a daemon for
the coordinator, in the background: one `DaemonInstance` of role `coordinator`, made from the
template `provisioner.crd.template` with that template's `coordinator` CPU and memory. The
orchestrator adds the coordinator's selected projects on that daemon by their repository URL, with
its own credentials, then starts the coordinator's session in its state area there. The daemon
shows in the provisioned daemons list as the coordinator's ([Provisioned
daemons](provisioned-daemons.md#a-coordinators-daemon)); sessions you start on it are that
coordinator's units. Its workers do not run there: each has a pod of its own.

`get_coordinator_runtime` gives the placement `dedicated` and the state:

| state | meaning |
|---|---|
| `starting` | its daemon is being made, is enrolling, or its session is starting |
| `running` | its daemon is linked and its session runs |
| `recovering` | its daemon was lost; a new one is being made and its session started there |
| `failed` | three attempts failed; `cause` says why, `cause_detail` gives the last error |
| `removing`, `removed` | it is being removed, or was |

The coordinator is `running` only once its daemon has linked and the session has started. A start
that fails (the daemon does not enrol within the bound, its image cannot be pulled, the daemon refuses
the session) deletes that daemon and counts one attempt; after the third the coordinator is `failed`
and no further daemon is made. `attempts` counts them. A start that only waits for room uses up no
attempt: it stays `starting` (or `recovering`) with the cause, goes on when there is room, and can be
removed while it waits.

| cause | why |
|---|---|
| `coordinator.pod.not_enrolled` | the daemon was not online within the enrol bound (`provisioner.crd.enrolSeconds`, 120 s) |
| `coordinator.pod.no_place` | every place of the template (`maxInstances`) is taken; the start waits for one |
| `coordinator.pod.quota_exceeded` | the namespace quota has no room for the pod; the start waits |
| `coordinator.pod.unschedulable` | no node has room for the pod; the start waits |
| `coordinator.pod.no_template` | the template is missing or cannot make pods; no daemon is made, the attempt counts |
| `coordinator.pod.retention_keep` | the template keeps volume claims (`storage.retention: keep`); no attempt is made |
| `coordinator.pod.failed` | any other failure, named in `cause_detail` |
| `coordinator.pod.lost` | its daemon was lost (see below) again within ten minutes of running |
| `coordinator.pod.session_ended` | its session ended again within ten minutes of running |
| `coordinator.pod.rollout` | a template change is replacing its pod; it stays `running` and no attempt is used |

A start while the daemon listener is not running waits for it and uses up no attempt.

`start_coordinator {coordinator}` (owner or operator) starts a new series of three attempts for a
`failed` coordinator, for instance after the template is fixed. It is refused `no_dedicated_pod` for
a coordinator without a daemon of its own, `not_failed` while it is starting or running,
`pods_unavailable` when the orchestrator cannot make daemons now (no coordinator template, or no
cluster connection when it started; the coordinator stays `failed`), and `removed` for a removed
one. `start_coordinator_session` is refused `dedicated_pod` for a coordinator with a daemon of its
own.

## When its pod is lost

The orchestrator watches a running coordinator's daemon. Its pod counts as lost when:

- its `DaemonInstance` is gone or failed (the pod and its claim were deleted, the node went away);
- its daemon stays unlinked longer than the relink bound, `provisioner.crd.relinkSeconds` (180 s),
  unless `provisioner.crd.onUnlinked` is `keep`. While the daemon's certificate is expired the bound does not run:
  the cluster was off, and the daemon [gets a new certificate](enrolling-daemons.md) once it runs again. If it
  does not come back within the bound, its pod and volume stay and the orchestrator logs a warning;
- its daemon comes back without the state area: its volume is new.

With `provisioner.crd.onUnlinked: keep`, which the [local stack](web-client.md) sets, a pod that is only
stopped or unreachable is never replaced and its workers are not ended while it is away: when it is back, those with a conversation are
resumed, and one that never ran a turn ends `stopped`. However often its pod restarts, that counts as no failure of the coordinator, and the time it ran before still counts as stable. One gap remains: a restart that the orchestrator did not see while the pod was away (the daemon is already linked at the orchestrator's first look at it, 2 s after it starts) is counted as one failed attempt. For the same reason a pod that crash-loops is never ended automatically: the orchestrator logs a warning when its session restarts more than three times in ten minutes, and you stop or remove the coordinator. A pod that never comes back
then waits for you: delete it, so that Kubernetes starts it again on the same volume, or remove the coordinator.
It is still replaced, once it is unlinked longer than the relink bound, when its `DaemonInstance` was deleted or its volume was emptied
(the instance's reason is then `IdentityMissing`: the pod finds no certificate and does not start the daemon). Workers on a daemon
without an instance (a static or a linked one) end as in the other mode, 15 minutes after it goes offline.
In both modes an orchestrator that starts makes a missing `DaemonInstance` of a running daemon again, on the volume it had.

A lost pod is retired: its daemon is removed from the provisioned daemons and its id revoked, so it
is refused if it ever links again, and the coordinator's units that were running on it read
`stopped` (they keep the daemon they ran on). The coordinator reads `recovering` while a new daemon
is made from the template; once it links, the orchestrator restores the state area there from its
latest backup (see *The backup to the orchestrator*), then starts a new session in it, and the
coordinator is `running` again.

The new session's first prompt says that the previous session was lost, and names the coordinator,
its projects and each unit that was interrupted (project, worktree, attempt, PR). It ends with what
became of the state area: restored from its last backup (naming the backup's commit, and that
changes made after it may be missing), or gone, starting empty. It is written from the
orchestrator's records alone and names no daemon. It is kept with the coordinator, so an
orchestrator restarted during the recovery sends the same one.

What is lost with a pod: the session's conversation, and whatever the state area held after its
last backup; with no backup, the whole of `memory.md`, `decisions.md` and `notes/`. What is not: the
coordinator, its projects, its units and their pull requests, which the orchestrator keeps. The
coordinator's volume holds nothing a recovery needs: deleting the pod and its claim together loses
only what the backup does not hold.

When only the session ends and the daemon stays linked, the session is started again in the same
state area, whose notes are kept; its prompt lists the coordinator's live units. A daemon that
relinks within the bound with its session still running changes nothing.

A change of the daemon template (its image, for instance) replaces the pod on the same volume, and
is not a loss. However long the new pod takes, or if its image never starts, the daemon is kept, the
coordinator stays `running` with the cause `coordinator.pod.rollout`, and no attempt is used; it takes
no goals until the pod is back. Restoring or fixing the template brings it back with no manual start.
The relink bound starts again when the rollout is over.

A recovery counts like a start: a loss within ten minutes of running uses up one attempt, and after
the third in a row the coordinator is `failed`, cause `coordinator.pod.lost` (or
`coordinator.pod.session_ended`). A restart of the orchestrator takes over the coordinator where
it was: a start or recovery under way goes on with the same daemon, and no second daemon is made.

## A pod for each worker

Where a coordinator has a daemon of its own, each worker it starts (`start_task` or `create_worktree`)
gets one too: a pod made for this one worker, with the template's `worker` CPU and memory and a volume
of its own. The orchestrator clones the project's repositories there with the project's GitHub token,
makes the worktree and starts the session. The pod holds no other worker and nothing of the coordinator,
so a worker that runs out of memory takes nobody with it. Workers that were started before an upgrade to
this version stay in the coordinator's pod until they end.

**Starting.** The start is answered at once, and the task shows *Its worker is starting* on the board. A
start takes from some seconds to some minutes, most of it the clone. When the daemon does not come
online, the pod fails or the clone breaks off, a new pod is tried, three in all; the board says which
attempt it is. A repository that refuses the clone, or an empty one, is not tried again. A start that
failed for good puts its task back into **Todo** with the reason, and the coordinator is told. Cancelling
the task while its worker starts takes the pod away.

**Waiting for room.** Each coordinator and each worker takes one of the template's places
(`maxInstances`, 10 by default). With no place free, or when a coordinator waits for one, a start is
refused and the task stays in **Todo**. When the cluster has no node or no quota left for the pod, the
start ends after two minutes, the task goes back to **Todo** with *Not started, there was no room*, and
the coordinator is told when to try again: after 5 minutes at first, up to an hour when there is still
no room. How much memory a number of workers needs:
[Room for coordinators and workers](kubernetes-install.md#room-for-coordinators-and-workers).

**Closing.** A worker is over when its task is **Done** or when the coordinator closed it. Done counts however it
came about: the runtime merged the pull request, somebody merged it on GitHub, or the worker reported success
without one. A worker that follows a project's flow first does the hand-off of its task, as
[After the merge](#after-the-merge) says, and is over when that has ended. Nobody has to ask for the removal. A worker that is over ends its turn first, for at most ten minutes. Then its pod is
removed, but only once nothing in it is unsaved: no changed or new file, no commit that is on no remote branch
and was not merged, no stash. Files that git ignores do not count. Else its files are **kept**, the
coordinator is told, and **Workers** lists the worker first, with the names of the files, commits and
stashes. The pod is given back all the same: only the volume stays, so the worker takes no place and the next
one can start. The row reads *Closed: its files are kept and take no place*,
with when the pod was given back, when the worker was last active and when the unsaved work was read.
You have two ways on:

- **Start session** makes the pod again on the same files and goes on with the same conversation, so that you can ask it
  to commit and push. When all places are taken, the row reads *Waits for room*: the next free place is
  kept for it, after a coordinator that waits and a task that [runs first](#put-a-task-on-hold-or-run-one-first). Once everything is saved, the worker is
  removed by itself. When you leave it with unsaved work and it does nothing for ten minutes, its pod is
  given back again. The worker of a task that is **Done** is yours from then on: see
  [After the merge](#after-the-merge).
- **Discard** shows the list once more and removes the files. It needs no pod and no place. This cannot be undone.
  When the work changed since you looked, you are asked again with the new list.

When the pod does not come back after three tries, the files stay, and the row says why; **Start session** tries
again.

When the list cannot be read, for instance while the daemon is offline, it is asked for again for a minute. Then
the pod is given back too: the files are kept, and the page says that what is unsaved is unknown, and why. Owners
and operators can do both; a viewer sees the list.

**While a task waits.** The worker of an open task that has nothing to do gives its pod back too, with its
files, its conversation and its unsaved work kept, so that the place goes to another task: when the task is
[on hold](#put-a-task-on-hold-or-run-one-first), when it is paused, and while it waits for its checks, for a review
or for the merge. Its task keeps its column, also its place in **Review and ship**. The row says *Its files are kept
and take no place*, with what is unsaved. A worker that waits for the answer to its question keeps its pod.

When the task needs its worker again, for instance because its checks failed, it gets a place in the column and a
place for its pod together, before every new start and after a coordinator that waits or a task that runs first. Until
then the board says *Paused: waits for room on its machine*. No attempt is spent by waiting. When the pod does not
come back after three tries, the task is **Blocked** with *its worker failed* and gives both places up; **Start
session** in **Workers** tries again.

An answer to a question that the worker asked before brings it back too, when its task is in **CI** or **Review and
ship**: it reads the answer in one turn, and gives the pod back again.

**Start session** also brings back the worker of a paused or waiting task, when you want to look at something with it.
The board leaves that session alone, and the pod is given back once no turn ran in it for ten minutes. While the task is
on hold, resume it instead.

**A restart.** When only the pod goes, for instance on a node's restart, for want of memory or because the
template's image changed, Kubernetes makes it again on the same volume. The worktree with its uncommitted files
is there, and a worker that has had at least one turn goes on with the same conversation. No attempt is spent.
The coordinator is told when a turn was cut off, and why the pod failed when it did: for want of memory, with an
error, or because the cluster evicted it, also when that was for want of memory on its node. One that ran out of memory starts again with more once you confirmed a larger
memory limit, after a turn that still runs ([When a worker needs more](#when-a-worker-needs-more)). Its session is then
started in the new pod, also if it had stopped in the old one; when that fails, the board and **Workers** show
*Its session did not resume* with the reason, and the coordinator is told the same. The coordinator's own pod is no part of this: when it is lost, its workers go on, and the
first prompt of the coordinator's new session lists them as running.

**Not reachable.** A worker whose pod does not answer for longer than `provisioner.crd.relinkSeconds` (180 s) is
marked *Its worker cannot be reached* on the board and under **Workers**, and its coordinator is told once.
Nothing is ended or made anew, however long it takes and whatever `provisioner.crd.onUnlinked` says, because its
volume may hold work that is nowhere else. When the pod is back, the mark goes, the coordinator is told, and the
worker goes on. When you know that it will not come back, **Discard** in **Workers** removes the pod. What is
unsaved there cannot be read meanwhile, so the dialog cannot list it. When its task is on hold or has no work for it,
the pod is given back after the same 180 s: the files are kept, what is unsaved is unknown, the mark goes, and a
coordinator that was told is told that the worker was put away.

**A loss.** When the pod's volume or its `DaemonInstance` is gone, what was not pushed is lost and no empty pod takes
its place. The worker reads *stopped*, its task is **Blocked** with *its workspace is gone*, the coordinator
is told once, and what is left of the pod is removed, which frees its place. What was pushed is on the
branch: ask the coordinator to close the unit and to queue the rest again.

**The sign-in.** A new pod has only the sign-ins the template gives it. Give the template one for each AI
CLI that your workers use ([A sign-in for the pods](daemon-templates.md#a-sign-in-for-the-pods)): a
sign-in you make by hand in a worker's terminal holds for that pod alone.

A worker's daemon is in the provisioned daemons list with its coordinator's name, and is managed by the
coordinator ([Provisioned daemons](provisioned-daemons.md#a-workers-daemon)).

## In the web client

The app opens on the **coordinator desk**: one coordinator, the chat with it and what it needs from you.

- **The list**, at the start edge, has **New coordinator** and every coordinator with its state in words, how many
  of its workers are not finished, and a badge with the number of things that need you. Press a row to work with
  that coordinator. The desk remembers it: a reload keeps it, two windows can each show their own, and a new
  window opens the one you used last.
- **The top bar** names the coordinator and its state, and holds its views **Chat**, **Board** and **Workers**;
  each coordinator keeps the view you chose. Its **details** control (ⓘ) shows the projects,
  [the models](#choosing-the-model-and-effort) it and its new workers use, and the conversation's usage. The
  **⋮** menu holds [**Coordinator settings**](#settings-of-a-coordinator-and-of-a-task), [**Token use**](token-use.md#a-projects-and-a-coordinators-page): what the coordinator and
  the tasks it handed out cost; then **Start** (never started) or **Start again** (after a failure), **Edit projects and models**,
  **Remove** and the session's rename, restart and end.
- **The chat** is the coordinator's own session: give it a goal there. After a recovery it notes that the earlier
  conversation is not restored, until you write in the new one. In a very low window the chat has no row of
  workers, so that the message box fits: open them from **Workers**.
- **The right column** shows [**Needs you**](#needs-you), the workers in short and the queue: the tasks still in **To do**, in the
  order they are to be taken, marked when they are first, on hold or blocked. The column button in the top bar
  hides it and shows it again, and the browser remembers the choice. The **Board** and **Workers** start without it, with one
  choice of their own for both. While it is hidden, the top bar counts what needs you, and the **⋮** menu opens **Needs you** and
  **Queue**.
- **All sessions**, at the foot of the list, says how many sessions there are and how many wait for you, and opens
  the [Overview](web-client.md#the-overview) with the tree of projects, worktrees and sessions. **Coordinators**
  there leads back to the desk.
- **[The connection and the plan usage](#connection-and-plan-usage)** are under it. Nothing is below the chat's
  [message box](web-client.md#structured-agent-sessions), which fills the chat's width and names the coordinator you talk to.

**New coordinator** asks for a name and the projects it may use; each project shows how many
repositories it holds. An empty name, no project ticked, or a name already in use is refused in
words, and nothing is created.

While the coordinator is not running, the chat's place says its state and the cause, for example *its session
ended*, with **Start** or **Start again**; it becomes the chat by itself once the coordinator runs. With no coordinator yet, the desk
offers **New coordinator**. The desk never names the daemon the coordinator runs on. A viewer sees the same desk
with a line that says it is read only, and no action. Everything follows the orchestrator's live feed.

### Connection and plan usage

One line at the foot of the list says **Connected** or **Not connected**, how many daemons are online, such as
*8 of 27*, and one plan percentage: the highest among the limit windows at or over their warning level, else the
highest of all. A window at or over its level adds "near the limit". While the client is not connected only that is
said.

Press the line for the rest: the connection, the daemons online and the Claude plan usage, with every window and
when it resets. Daemons that report the same readings share one entry that says how many they are; point at it for
their names. **Escape** or a press elsewhere closes it.

When the list is collapsed, a mark at the foot of the rail stands for the line: connected, near a plan limit, or not
connected. Point at it or focus it to read the words; press it to open the same panel.

### Choosing the model and effort

**New coordinator** also offers a model and an effort level for the coordinator's own session, and a
default for its workers. **Edit projects and models** in the **⋮** menu changes them later, and
[**Coordinator settings**](#settings-of-a-coordinator-and-of-a-task) changes the workers' two. Each is
**Default** until you pick one: the models are `sonnet`, `opus` and `haiku`, the
levels `low`, `medium`, `high`, `xhigh` and `max`. A change applies to sessions started afterwards;
no running session is restarted or switched (the model and effort chips in its chat do that).

**Settings** > **Coordinators** has the default models for every coordinator and every worker. An owner
or an operator picks one of the same models for each, and it is stored at once. While one is set,
**Default** names it, as in *Default (Opus)*. Settings has no default for the effort. A session takes the
first model that is named:

| Session | 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| A coordinator's | chosen for the coordinator | **Settings**, coordinators | the AI CLI's own | |
| A worker's | named when it is started | chosen for the coordinator's workers | **Settings**, workers | the AI CLI's own |

A default in Settings holds for the sessions started after you changed it, also of coordinators and
queued tasks that were there before. Sessions that run or are resumed keep their model.

A worker the coordinator starts takes the workers' default for whatever the start does not name
itself. A worker started without the structured interface takes neither. A daemon that is too old to
take them starts the session on the defaults instead.

The bar's **details** show what the coordinator runs on, or what its next session starts on while none
runs, and what new workers start on. Each row under **Workers** shows its worker's model and effort. The model is the one the
CLI last reported.

### On a phone and in a narrow window

Below 600 px the desk is one column: the name and state in the top bar, the first thing that needs you (*1 of 3*), one row that
sums up the workers, and the chat. Answer the question there and the next one takes its place. The badge and
*1 of 3* open the whole **Needs you** list, the workers' row opens **Workers**, and the **⋮** menu has all four views:
**Needs you**, **Board**, **Workers** and **Queue**, beside the coordinator's actions. **Back to chat**, or the
browser's Back, leaves a view. The navigation icon (☰) opens the list of coordinators, with **New coordinator**,
**All sessions** and the status line. It has a small mark while another coordinator or a session waits for you.

Between that and a wide window, where there is no room for the right column, the tabs stay, the first thing that
needs you and the workers' row are above the chat, and the **⋮** menu opens **Needs you** and **Queue**.

### Workers

The **Workers** tab lists the workers the coordinator started in a table across the pane, one row each:
**Task** (its name, or the project's where it has no task), **State**, **Project** (with its repository count),
**Model and effort**, **Last activity** and **Pull requests**, each as `#number · state · CI status`. Where the
table is narrower than 800 pixels, as on a phone or with the right column shown in a small window, each worker is a
stacked row. The states are *working*, *waiting on you* (a question escalated to
you, or a permission prompt), *ready for review* (it reported done with a pull request), *done*
(its task is done, or the coordinator closed it), *failed* and *stopped*. A worker with a pod of its own also says when that pod
is starting, cannot be reached, is checked for unsaved work, given back with its files kept, waiting for room to come back, or being removed. Kept and unreachable ones come first, then rows that need you, then the most
recently active; finished rows are greyed and collapsed under **Show finished**. A worker's name opens its
own transcript, with **Back to** the coordinator. With no workers yet, the list tells you
to give the coordinator a goal. A worker that waits for your answer has **Go to its question**, which shows it in
the right column, or in the **Needs you** view while the column is hidden. The right column has the same workers in
short: the task's title, the state and the pull requests.

### Board

**Board** shows the work of each project the coordinator has selected as a kanban board. A task goes
through the columns from left to right:

The columns share the width, and the board scrolls sideways where they would get too narrow. A task's actions
are in the **⋮** menu of its card; what it waits for, a block, a refusal and an error show on the card itself.

| Column | What happens there | Limit at first |
|---|---|---|
| **To do** | The task waits until the coordinator starts it. | none |
| **Plan** | Its worker reads the code and records a plan. | 3 |
| **Implement** | Its worker changes the code and opens a pull request. | 2 |
| **CI** | The checks of the pull request run. | 6 |
| **Review and ship** | The checks are green; the pull request waits for the owner's approval and its merge. | 10 |
| **Done** | The pull request merged, or the task ended another way (*failed*, *cancelled*, *rejected*). | none |

`2/3` in a column's header means two of its three places are taken. The limits belong to the project
and count the tasks of all its coordinators; a task of another coordinator says so. A column with no
free place is marked **Full**, and **Over the limit** when you lowered the limit under what it holds:
nothing stops then, but nothing enters until there is room. A task that gave up its place because its
worker stayed [dead](#when-a-worker-is-dead) is not in `2/3`; the header counts it apart, for example
*1 without a place*.

The coordinator starts the tasks in **To do**; from there on a task moves by itself, and only when
the next column has a free place. Until then it is **paused**: it stays where it is, says what it
waits for, and its worker is told when it may go on. You cannot drag a task to another column.

A card that waits for **Implement** also shows its position in the line, for example *Paused: waits for a free
place in Implement, position 2*. Position 1 is the next to get a free place. The line is counted per project,
over the tasks of all its coordinators. Blocked tasks, tasks on hold and tasks whose dependency is not ready
are not in it and have no position.
A position is where the task stands now, not a promise: it can get worse, because a task that returns from a
later phase, or one marked to [run first](#put-a-task-on-hold-or-run-one-first), goes before it.

- A task that comes after another one can start when that one is in **CI**. When its own checks are
  green first, it is paused without a place until the other one is in **Review and ship**, so it
  never holds up the task it waits for. Such tasks are the second number in the header, for example
  *1 paused*.
- When a reviewer asks for changes, the task goes back to **Implement** and its worker gets one
  message with the review. Failed checks and conflicts with the base do the same, unless you want to
  be asked first ([Failed checks and conflicts](#failed-checks-and-conflicts)). The message has the
  failing checks with their links, or the conflict and its base branch. A task that comes back goes before new ones and may stand
  one place over the limit; when that place is taken too, it waits where it is, marked **Returning**.
- **Sent back by failed checks: 1/3** counts how often that happened. The third time blocks the task,
  and one question with all the failures waits for you under **Needs you**. Only you can answer it, and only there: what you type to the coordinator in the chat is
  no answer to it. Pick **Go on**, or write what the worker should do. Any answer reaches the worker, the
  count starts again at 0, and the task goes on; to stop the work, ask the coordinator to close the unit. When the
  worker reports a new fix and its checks pass, the question goes away and the task moves on without you.
- **Its worker is parked** means the task needs no worker now: its checks run, it waits for your
  review, it is blocked by its failed checks, or it is done, also when you merged it on GitHub. The worker's session is stopped and gives its room
  to other work; its worktree and its conversation stay. When the task needs it again the same
  session resumes, and when that fails three times a new one starts in the same worktree. When its
  machine has no room, the task says that it waits for it.
- **Blocked** says that someone has to act. The task keeps its place, unless its worker is
  [dead](#when-a-worker-is-dead), and the coordinator is told once. The mark goes away by itself when its
  cause does:

  | Cause | What to do |
  |---|---|
  | its worker waits for an answer | Answer the question. |
  | it waits for your go-ahead | Its checks failed or it conflicts, and **Fix automatically** is off for it: answer under **Needs you**, or turn it on. |
  | the task it waits for did not succeed | **Remove dependency** on the task lets it go on alone. |
  | its checks failed too often | Answer the question under **Needs you**. Green checks of a new report clear it too. |
  | its worker failed, or stopped | Choose **Restart worker** on the card, or **Open worker** to see why first. Once the worker runs the mark goes, and it is told to go on if the task needs it now. Or ask the coordinator to close the unit. |
  | its worker cannot be reached for now | Nothing at first: the worker goes on when its pod or its machine is back. A machine that several workers share gets this mark when it is offline for longer than 180 seconds and the task needs its worker; one that waits for an update does not count as offline. See [A pod for each worker](#a-pod-for-each-worker) for a pod that stays away. |
  | its workspace is gone | The worktree or its machine is lost: ask the coordinator to close the unit and queue the task again. |
  | its pull request was closed without a merge | Reopen it: the runtime sees that within a minute. Or open another one in the same repository and ask the coordinator to watch it for the task, or to close the unit. |
  | its project is not selected, or was removed | Select the project again. |

- **Not started** says that the last start was refused because the project lacks something its worker
  needs: a GitHub token for its repository, a Git author, or both. Each missing item is named, with
  a link to the project's settings ([What a worker needs](#what-a-worker-needs)). The text goes
  away with the next start, not when you save the setting: ask the coordinator to start it again.
  It says so too when the flow files in the project's repository have mistakes, each with its file and line, or could not be
  read: see [When a task starts](project-flows.md#when-a-task-starts).
- **Back in To do: the issue is not ready.** says that a worker looked at the task and found parts missing, each named below. Complete the
  issue and have the task started again: see [A task that is not ready](project-flows.md#a-task-that-is-not-ready).
- A task whose GitHub issue has the label `fast-path` skips **Plan** and is marked **Fast path**. When GitHub does not tell the labels,
  the task does not start (`flow_unreadable`); a later start tries again.
- **Show plan** in a task's menu opens the recorded plan. For a task with an issue, the plan is also one comment
  on that issue; a new plan edits the comment.
- **Open worker** opens the transcript of the task's worker.
- **Restart worker**, under **Open worker**, is there as soon as a task is **Blocked** because its worker
  failed or stopped, unless the task is on hold. It starts the same session again in the same worktree,
  with its conversation, and asks nothing. Owners and operators have it, also for a task of another
  coordinator. The card says *Restarting the worker…* meanwhile. When the restart does not work, the card
  says why, the task stays **Blocked** and you can try again.

#### When a worker is dead

A worker is dead while its task is **Blocked** because it failed or stopped, cannot be reached, or its
workspace is gone. A worker that is parked, on hold or waits for your answer is not dead.

**Its place is freed.** After 15 minutes the task gives up its place, and waiting tasks can use it. The
card stays in its column with its cause and says *Holds no place*. It does not move or merge, but you can
still cancel or reject it, or send it back to **To do**. Nothing of the worker is removed: its session,
worktree, branch, pull request, conversation and pod stay. The 15 minutes count from the first of these
causes, also when the cause changes, and start again once the worker has run.

**When the worker runs again,** by **Restart worker**, from its session, or because its machine or
workspace is back, the mark goes within a minute. Other causes of **Blocked** stay. A task that gave up
its place takes one as soon as there is room, before new tasks. Until then it says *Resumed: waits for a
free place*, does not move, and its worker is parked once its turn ends. With the place the same
session is resumed and told to go on, if the task needs it. A task in **Review and ship** keeps its
approval, and the wait does not count towards the reminder.

The order in **To do** is a priority hint: **Move up** and **Move down** move a task, and **Cancel task**
cancels it. Moving a task starts nothing. A task that comes after one you cancel is blocked, and the
coordinator is told. A viewer sees the board without these actions
and without **Remove dependency**. On a phone the board opens from the **⋮** menu
and shows one column at a time; the buttons above it name each column with its count.

When a place frees, the coordinator gets one *capacity free* message naming the tasks it could
start; it never has to check by itself. Besides the limits of each project, one limit covers **Plan**
and **Implement** of all projects together (8 at first): it stops new starts only.

You change a project's limits in Settings › Projects
([The limits of a project's board](projects.md#the-limits-of-a-projects-board)).

### Settings of a coordinator and of a task

**Coordinator settings** in the **⋮** menu holds what you set for one coordinator. Each change is saved at once.

- **Approval before a merge**: **Required**, **Not required** or **Default**, which leaves it to each project.
- [**Fix failed checks and conflicts automatically**](#failed-checks-and-conflicts).
- **New workers**: the [model and effort](#choosing-the-model-and-effort) they start on.

**Which approval holds.** The coordinator's setting goes first, then the project's
([**The setting**](#approval-and-merge)), then the installation's default, which is **Required**. A coordinator
without a setting of its own behaves as its projects say. The view says where the value comes from: this
coordinator, the project or the installation; when its projects differ, it lists each.

**Who.** Only an owner changes the approval, in either direction. While a coordinator is set to **Not required**,
only an owner can add a project to it, also a project whose own setting requires approval.

**Confirmation.** A change that lets merges go without approval asks the owner to confirm. It names the projects
reached, the tasks in **Review and ship** that will no longer need approval, and the projects that count pull
requests without checks as green. Adding a project to a coordinator set to **Not required** names the added
projects. When the lists change before you confirm, you see them again.

**When it takes effect.** From the next merge, with no restart and without interrupting a worker. Setting it to
**Required** also stops an automatic merge that was not yet sent to GitHub. A merge an owner approved still
goes out.

The board follows the value that holds: a project that merges without approval for this coordinator says
**Merges without approval**, with the source, and a task that differs from its project's line says so on its
card. No agent can change the approval; a coordinator can
[read it](agent-tools.md#the-coordinators-task-queue).

### A refused report

A worker reports its pull request only after the check and the review of [the project's flow](project-flows.md#how-a-flow-runs) passed for its
commit. When one of them did not, the report is refused with the missing steps named, and the task stays in **Implement**. The worker runs
them and reports again; you need to do nothing. If it ends its turn instead, its coordinator is told which steps are missing. Its own
`watch_pr` for the task is refused in the same way, so it cannot get round them. The coordinator answers a worker whose step
cannot pass, or closes it and queues the work again after the flow was corrected.

The card says *Not accepted* with the pull request, its commit and each missing step, until the report is accepted or the pull request is
closed. How far the task is with its steps stands above it, and **⋮** › **Steps** lists all of them
([What the card shows of the steps](project-flows.md#what-the-card-shows-of-the-steps)).

### Failed checks and conflicts

You choose whether workers fix failed checks and merge conflicts without asking. Every coordinator has
the switch **Fix failed checks and conflicts automatically** in its
[**Coordinator settings**](#settings-of-a-coordinator-and-of-a-task), on unless you turn it off. Every unfinished task's card has the switch **Fix automatically**. It shows the value in
force and **Follows the coordinator** until you flip it; then the task keeps its own value (**Set for
this task**), and **Use coordinator's setting** takes it back. There is no setting for a project or for the
whole installation. An owner or an operator changes both; a viewer sees them. No agent can change
either: a coordinator can only read the value of each of its tasks. Both values survive restarts, and
every change and every answer below is in the audit log.

**On.** A failed check or a conflict on a task in **CI** or **Review and ship** returns the task to
**Implement**, and its worker is told once. A conflict that appears while the worker is still in
**Implement** is told to it where it is. The worker merges the base branch into its branch (no rebase,
no force push), resolves the conflict, pushes and reports the pull request again. Failed checks count
towards the three attempts; a conflict alone does not.

**Off.** The task stays in its column, keeps its place, takes none in **Implement** and is **Blocked:
waits for your go-ahead**. The worker is not told, the task is not merged, the hours it waits do not
count towards the reminder for **Review and ship**, and you cannot approve it until the trouble is
gone. An approval you gave before is kept while it waits, and is void once it returns or gets a new
commit. A question waits under **Needs you**, naming each pull request with its failed checks and its
conflict:

- **Go on** returns the task for what the question named. This return does not count towards the three
  attempts.
- **Leave it** closes the question and the task keeps waiting; the card says who left it. The same
  trouble does not ask again. Turn on **Fix automatically** to let the worker fix it.

Only you can answer, only in the app: neither a coordinator nor a worker can, and there is no answer in
your own words. The question shows the current trouble, so an answer to one that has since changed is
not taken. It closes by itself when the trouble clears, a new commit replaces it, the task ends, the
value turns on or you ask for changes; a card you had pressed then says so until you choose **Hide
question**. New trouble asks again.

**A change while work is in progress** applies at the next look at each task, without restarting or
interrupting a worker. Turning a task **On** returns it at once, also after **Leave it**. Turning it
**Off** leaves with the worker what it was already told, and holds what it was not. The messages a
worker gets state the rule in force, and the latest one wins.

### Put a task on hold, or run one first

You can stop the work on a task for a while, and you can say which task gets room before all others. Both work on
every unfinished task of the board, in each column, also on a task of another coordinator and while its
coordinator is stopped. A viewer sees the marks and cannot give these orders. You can also ask the coordinator
for them; it does neither on its own.

**Put on hold** stops the task's worker, also in the middle of its turn, and gives its place in the column and its
room on the machine to other work. The task keeps its column, branch, worktree with every change, pull request and
conversation. Until you press **Resume** nothing starts, moves or merges it, and nobody is told that it is stuck or
lost. The column's header counts such tasks beside the others, for example *1 on hold*.

- When you hold a task whose worker is still starting in a pod of its own, the start ends and the task is back in
  **To do**, on hold, where it was.
- A question of a held worker stays open and you can answer it. The worker reads the answer when the task goes on.
- A held task in **Review and ship** can be rejected, not approved.
- When checks fail or a review asks for changes meanwhile, the task goes back to **Implement** after you
  resume it, with one message about what happened.
- Where workers have pods of their own, a held worker gives its pod back and takes no place, however long the hold
  lasts. Its files stay, and the task goes on in the same conversation once there is a place.
  A worker whose worktree the coordinator deleted meanwhile does not go on when you resume its task.

**Resume** lets the task go on as soon as there is room, before new tasks. Until then it says *Waits for a
free place*. Its worker goes on in the same conversation, and is told that it was stopped. When the worker had
failed or stopped, **Resume** takes that mark away and the worker is started once the task has its place.
If it stops or fails while the task still waits, the card says *Holds no place* at once, and you can
[restart it](#when-a-worker-is-dead).

**Run first** opens a list of what is full and which tasks have that room. Tick those to put on hold for
it; the dialog says when it is enough. You need not tick any: the task then gets the next place that is free. A task
that it comes after cannot be ticked. The task is marked **First** and:

- it starts by itself, also in a project without auto-start, and goes before every other task in each
  column;
- the room that it needs is kept for it as it gets free: no other start gets it, and the coordinators are told so;
- it says on the board what it still waits for: room and who has it, with the tasks that wait for a person
  marked; the task it comes after; a coordinator that does not run; a start that failed (press
  **Run first** again to try once more); or a cluster without space, with the time of the next try.

When several tasks are first, the one you marked last goes before the others. **Not first any more** takes the mark
away, and it goes by itself when the task ends. The tasks you put on hold for it stay on hold until you resume
them; their coordinator is told to ask you.

### Approval and merge

The runtime merges the pull requests of a task in **Review and ship** itself. It does that only while
every check is green, the task is not blocked, and the task it comes after is done. Whether it also waits
for an owner's approval is set [for the coordinator](#settings-of-a-coordinator-and-of-a-task) or for the project.

| Approval that holds | GitHub requires a review | What happens |
|---|---|---|
| required (the default) | no | The task waits for the owner's approval, then merges. |
| required | yes | The task waits for the owner's approval and for the review on GitHub, then merges. |
| not required | yes | The task waits for the review on GitHub, then merges. |
| not required | no | The task merges once its checks are green. |

- **Trouble.** A task with a failed check or a conflict is not merged, and while it waits for your
  go-ahead a new approval is refused ([Failed checks and conflicts](#failed-checks-and-conflicts)).
- **Who decides.** Only an owner approves. An owner or an operator can ask for changes, reject a task,
  or try a refused merge again. All but an approval need a note. The first decision counts; a later one
  is told who decided first. No agent tool can approve.
- **Taking an approval back.** While the merge still waits, the owner can use **Withdraw approval** on
  the task's card, or under **Needs you** once the task is overdue there. Nothing is merged and the
  task waits for approval again. It is refused once the merge was sent to GitHub or a pull request of
  the task is merged, and it is not offered where the task merges without approval. A draft that the
  approval made ready for review stays ready.
- **What is approved** is the exact commit of each pull request. A new commit makes the approval void,
  and so does anything else that takes the task out of **Review and ship**.
- **Asking for changes** sends the task back to **Implement**, and its worker reads your note.
- **Rejecting** closes the pull requests unmerged and keeps their branches. The task ends as
  *rejected*, or goes back to **To do**, keeps its plan and your note, and starts next time on a new
  branch.
- **Drafts.** The first approval makes a draft pull request ready for review. Where no approval is
  needed, that happens just before the merge.
- **A second approval.** To have another person approve too, require a review with a branch
  protection rule or a ruleset on GitHub. The runtime never passes such a rule, also when its token
  could.
- **A refused merge** keeps the approval, and GitHub's reason is kept with it. The merge is sent again
  when the pull request changes or when you try again. A conflict, or a branch that is behind its base
  and must not be, sends the task back to **Implement**.
- **When GitHub does not answer**, or the token cannot do what is asked, the runtime tries again after
  10 seconds and then waits twice as long each time, up to an hour. The board shows the reason, and
  trying the merge again skips the wait.
- **A pull request that was closed on GitHub** leaves nothing to approve. You can still ask for changes
  or reject the task.
- **Merged without approval.** When somebody merges the pull request on GitHub before the owner
  approved it, the task is done and is marked so, and the coordinator is told once.

The runtime merges by squash when the repository allows it, else with a merge commit, else by rebase.
The project's GitHub token needs write access to pull requests and contents.
Every decision, merge and change of the setting is in the audit log.

**In the web client.** The menu of a task in **Review and ship** has **Approve**, **Ask for changes** and
**Reject**. Each opens a dialog with the pull requests and the commits the decision is about. When a
commit is pushed while the dialog is open, it says so and sends nothing until you choose **Show the new
commits**. An operator sees **Approve** switched off with the reason; a viewer sees none of them, and
neither does a task of another coordinator: decide about that on its own coordinator's board. When
**Implement** has no place for a task you asked changes for, it stays in **Review and ship**, marked and
without these actions, until it can go back.

The task then shows who decided, **Merging now** while the merge is under way, and GitHub's reason when
a request failed, with **Try the merge again**. A finished task says **Merged automatically, without an
approval** when the task needed none, and **Merged on GitHub without the owner's approval** when
somebody went past it.

When a repository has several pull requests of the task, only the latest one is decided about and merged.

**The setting.** An owner switches a project's approval off and on in Settings › Projects, under
**Board limits**. It holds for the coordinators that have
[no setting of their own](#settings-of-a-coordinator-and-of-a-task). Switching it off names the tasks in **Review and ship** that would then merge, and asks you to confirm; it
also warns when the project counts pull requests without checks as green.

### After the merge

A task that is **Done** may still have a worker at work: it gets one more turn, the hand-off, checks the acceptance lines on the default
branch, comments them on the issue and closes it. The task takes no place meanwhile, and the next ones go on. Its worker is closed, and
its pod goes, once the hand-off is over. Where workers have pods of their own, the pod may have been given back while the task waited for its
checks, a review or the merge. Then it comes back for the hand-off on the same files, with the same conversation; when all places are taken
it waits for the next free one, as long as it takes. A project can change the steps, see
[After the merge](project-flows.md#after-the-merge) in *Project flows*.

**Messages.** Until the hand-off is over, what the coordinator sends the worker, and what the coordinator or you answer it, reaches it.
After that nobody would read it, so it is refused at once with `task_finished`, and nothing is stored: for more
work, make a new task. The task stays Done. This also holds for a task that had no hand-off, and while you have the
worker's session open yourself. What the worker had not read when the hand-off ended is told to the coordinator, as
`answer_undelivered`.

**The pod.** It is removed when the hand-off is over and nothing in it is unsaved, as *Closing* above says. When you
start the worker's session yourself, during the hand-off or after it, with **Start session**, also while its pod is on its way back, or with a message to it while it
is down, the session and its pod are yours: Micold neither stops
the session nor removes the pod, however long nothing runs in it and also when everything is saved. It takes the
place of a worker until then. When you stop or delete the session, or a minute after it ended by itself, the
pod goes once everything in it is saved; with unsaved work its files are kept as before. When its daemon does not answer,
stopping the session is refused, and the pod is given back all the same, with its files kept; so it is when the pod itself
fails. **Discard** removes it at any time.

The coordinator is told only when something is left:

| Event | Means | What to do |
|---|---|---|
| `issue_left_open` | The hand-off ended and the issue is open, or could not be read for 10 minutes (`unknown` says why). It has the worker's `outcome` and `report`. A task without an issue sends it when its worker says that something is left | See to what is left, for more work with a new task, and close the issue once nothing is |
| `hand_off_given_up` | The worker did not finish the hand-off, or its pod did not come back for it, with the `reason`. The task stays Done | Check the acceptance lines yourself and close the issue, or make a new task |
| `answer_undelivered` | The hand-off is over, and the worker did not confirm that it read this answer or message; `text` is what was sent | Make a new task when it asked for more work |

### Review a task's changes

Every task whose worker has started has a **Review changes** button, beside its pull request where it
has one: on the board card, the workers' lists, the decision dialog and a question about its failed
checks. It opens the changes of the worker's worktree, per file, on its pull request where there is one.

Write a note, comment on lines, and press **Send feedback**: both reach the task's worker, a parked one
is brought back, and the task stays in its phase. In CI and REVIEW/SHIP, **Request changes** sends the
same and returns the task to IMPLEMENT. In REVIEW/SHIP an owner can also **Approve** here. The feedback
stays in Micold; nothing is posted to the pull request. A viewer reads the changes only.

### Pull requests

A pull request chip reads `project/repository #number · state · CI status` once a worker
reported it ([the PR tools](agent-tools.md#pull-requests-the-runtime-watches)). The runtime reads
each pull request from GitHub with the project's token, about every 20 seconds while one is open,
and keeps the chip current. In the Workers table and on a board card, where the project is already named,
the chip is `#number · state · CI status`; a card with pull requests in several repositories names each
one's repository above it. When GitHub cannot be read, CI shows *unknown* and **Pull requests**
under the workers says why (for example, the project has no GitHub token for the repository).
When a chip has the pull request's GitHub page, it opens it in a new tab; nothing on the page
changes the pull request. **Pull requests** lists every pull request the coordinator watches, with
its failing checks and whether a reviewer asked for changes. The runtime closes the worker of a
task that is **Done**, also when somebody merged the pull request on GitHub, once its [hand-off](#after-the-merge) is over,
and stops its session once its turn is over. A worker without a task on the board shows **Ready to close** once its latest pull request in each repository
merged; it becomes *done* when the coordinator closes it.

### CI on the default branch

The runtime tells a running coordinator when GitHub Actions fails on the default branch of a repository of its
selected projects (`main_ci_failed`), and when the jobs that failed have passed again (`main_ci_recovered`), each
once and within about a minute of the end of the run. The same failure in the next run is not told again; a job
that newly breaks is. The runtime starts no fix by itself: the coordinator decides what to do, or asks you.
There is nothing to switch on, but the project's GitHub token needs *Actions: Read-only* and
*Metadata: Read-only*; without them the coordinator is told nothing of it.
[CI on the default branch](agent-tools.md#ci-on-the-default-branch) says what is in the events and when none comes.

### When a worker needs more

A coordinator can read how each of its workers is doing: its memory and processor use beside their limits, its free disk,
how often it was restarted and why it failed last. So it can tell you that a build was killed for want of memory, with the
numbers, and nobody has to look into the cluster.

It cannot change how workers run. It **proposes** a change to you: the memory limit, the memory request, the processor limit, the model or the
effort of a project's workers, a [start-up script or a variable](#a-start-up-script-and-variables), or
[something added to their harness](#additions-to-the-harness). A proposal is a card in **Needs you**, above the chat on a phone, and shows:

- the project, the setting, and the value now and the proposed one,
- for a script, instructions, a skill, a hook or an MCP server the whole new text and its difference from the one of now;
  a long one is folded, and its line says how long it is. A long value of a variable is shown the same way, the one of now
  too. A character that you could not see, or that turns the direction of the text, is shown as its code, such as `[U+202E]`,
- the reason in the coordinator's words, and the evidence: what failed, how often, when last, and under which limit and memory request,
- for a memory value, both that **the next worker's pod** will have, and whether its request is then the same as the limit,
- how many workers it reaches, and whether one is started again for it,
- a warning when the value is above the administrator's limit. You can confirm it all the same,
- *no measurement supports it*, when the coordinator says that you asked for the change.

**The two memory values.** The *memory limit* is the most that a worker may use, and one above it is killed. The *memory request* is
what the cluster keeps free for it. A lower request lets more workers find room; a higher limit lets one build something large. They
are two settings with a proposal each. Both proposals can be open at once, and you can confirm them in either order. A request can be at
most the limit in force, and a limit cannot go below the project's own request: the coordinator then has to propose the other one first.
A larger request needs a worker that was killed or evicted for want of memory, or your word in the chat; that a worker uses more than it
requested is normal and no reason. You can ask for both in the chat: "give the workers a request of 2 GiB and a limit of 10 GiB".

**Confirm** puts the value in force for the project: every worker that starts later has it, of every coordinator. A running
worker is not stopped for it and gets a new size with its next pod, except one that ran out of memory, which starts
again after its turn when the memory limit is raised. No worker starts again for a memory request, but one that waits for room asks for
the new request at once. A model and an effort hold for new workers only. **Decline** changes nothing; you can add a note for the coordinator. A note goes with a decline only.

Nothing changes before you press **Confirm**, and only owners and operators can. What you write in the chat is no answer to
the card. A proposal waits as long as it takes, also over a restart. A newer one for the same setting takes its place;
when you answer the older one in that moment, nothing is changed and the card says so. The same holds when the value was
changed meanwhile. When the value cannot be stored in the cluster, the card says why and stays open.

After a decline the coordinator cannot repeat the proposal until there is new evidence, or you ask it for the change. Every confirmed change is in
the [worker settings of the project](projects.md#how-a-projects-workers-run), where you can take it back.

#### A start-up script and variables

A **start-up script** prepares a worker: it can fetch a tool that the project needs, or fill a cache. It runs in the home
of the worker's daemon each time the worker's pod starts, also when only its container starts again, before the session
starts or goes on, so it must bear to run more than once. A first line such as `#!/bin/bash` chooses the shell, else it
is `sh`. It has the rights of the worker and no more: it is not root and installs nothing into the system. It can fetch
programs and libraries for itself with [`micold-apt`](kubernetes-daemons.md#system-packages-without-root).

It has 10 minutes. When it fails or takes longer, the worker's session starts all the same, and the coordinator is told
once until the script changes. How it ended, how long it took and the end of its output are in the project's worker settings.
Secrets that Micold knows, and what looks like one, are taken out of the output.

A **variable** is given to the script and to the worker's session. When the project's repository sets the same variable in
`.claude/settings.json`, the session has the repository's value, and the settings show yours as *Not in effect*.

A running worker gets a new script or variable with its next pod.

#### Additions to the harness

When workers repeat a mistake, a coordinator can propose to add to what the project's repository gives them:

| Addition | Is |
|---|---|
| extra instructions | one text that each worker gets after its role; every other instruction goes before it |
| a skill | the text of a `SKILL.md` |
| a hook | commands that run at events of the session |
| an MCP server | an entry as in `.mcp.json` |

They are added and replace nothing. When the repository has a skill, hook or server of the same name, its own is used, and the
settings show the added one as *Not in effect*. No file of them is written into a worktree. Workers of an AI CLI other
than Claude Code get none.

No addition gives a worker a permission: one that names permission rules is refused, and an added hook can block a tool call
but never allow one. Each text has at most 64 KiB. A text or a variable that looks like it holds a credential is refused before it is stored or shown, and so is a
variable that Micold sets itself, or that changes sign-in, permissions or where the worker sends its requests.

### Needs you

**Needs you** lists what waits for you on this coordinator, the oldest first:

- **Questions**: the ones the coordinator escalated, and every question of a coordinator that failed or was
  removed. Each says who asked and when, and its text. Press an option to answer at once. The question about failed
  checks also takes **Answer in your own words**, and a question without options shows the text field.
  The question whether a worker may fix failed checks or a conflict takes only **Go on** or **Leave it**
  ([Failed checks and conflicts](#failed-checks-and-conflicts)).
- **Proposals** to change how the workers of a project run, answered with **Confirm** or **Decline**
  ([When a worker needs more](#when-a-worker-needs-more)).
- **Tasks that wait in Review and ship** longer than the project's *hours in review*, each with what it waits
  for: your approval or, for example, a review on GitHub. **Open the Board** leads to where you decide.
- **Questions whose asker has stopped**, which can only be dismissed and are not counted.

An answer reaches the asking session once, even if that session was resumed or restarted, and the card goes. The
first answer wins: if someone answered before you, the card says who and what, and yours is not sent; **Hide
question** puts the card away. A viewer
reads the list but cannot answer.

The badge on the coordinator's row counts the questions and the tasks. The Overview's **Questions for you** (under **All** and **Needs you**) counts the questions of all coordinators. A browser notification fires once per
newly waiting question when the page is hidden or another coordinator or page is open, and pressing it opens that
coordinator. While the browser has not been asked, **Allow notifications** is at the end of "Needs you". An answer clears the badge in every open window of yours.

## Starting a coordinator's session

`start_coordinator_session {coordinator, daemon}` starts the coordinator's session on a daemon you
can reach. Without `daemon`, the orchestrator chooses one: an online daemon at the current version,
with room for a session, that holds or can clone every repository of the coordinator's projects
([Projects and their repositories](projects.md)); when none qualifies the start is refused
`no_capacity`. The answer, and `get_coordinator_runtime {coordinator}` afterwards, give the
coordinator's runtime: its state (`not_started`, `running`, `removed`), its session and the
briefing it started with. Neither names the daemon.

The session is briefed from the orchestrator's records: the coordinator's name and its selected
projects. A coordinator with no selected project is allowed; its briefing says it has no projects.
Emptying the selection of a running coordinator does not stop it.

The start is refused when:

| case | answer |
|---|---|
| the coordinator is the built-in `implicit` one | `implicit_coordinator` |
| the coordinator was removed, or is being removed | `removed` |
| the coordinator runs on another daemon | `running_elsewhere` |
| the daemon is offline | `daemon_offline` |
| the daemon is too old to hold a state area | `daemon_too_old` |
| the coordinator has a daemon of its own | `dedicated_pod` |
| a session already runs in the coordinator's state area there | `occupied` |
| you are a viewer | `forbidden` |

## Working in selected projects

A coordinator works only in the projects selected for it. It starts workers with `create_worktree`
and `create_session`, naming the project; the orchestrator places each worker on a host that has
room and can reach every repository of the project. A call naming a project outside the selection
is refused `project_not_assigned`: ask the user to add the project to the coordinator. A change of
selection applies to the next call: workers already running in a removed project finish, and new
ones are refused; a project added is usable at once.

A coordinator reaches only its own workers. Results name the project and worktree as
`project / worktree` and never a host. A worker cannot start workers: its `create_worktree` and
`create_session` are refused.

## What a worker needs

A worker commits, pushes and uses `gh` on its own, so a coordinator can start one only on a project
that gives it both of these:

- **A GitHub token** for each of the project's repositories, which can push to it. It is the token mapped to
  the project, or the only one declared for the repository's owner. A repository that is not on
  github.com needs none.
- **A Git author**, a name and an email: the project's own, or that of a daemon
  ([Git author of a session](daemon-configuration.md#git-author-of-a-session)).

Both are in the project's settings ([Projects](projects.md#github-access-and-git-author)). The
worker gets them when it starts and keeps them when its daemon restarts or is replaced: it is
signed in to `gh`, pushes with the project's token and commits as the author. The audit log records
each hand-over (`token.handed`) with the coordinator, the token's name and the project, never the
token itself.

When one is missing, `start_task` and the coordinator's `create_worktree` are refused
`access_missing` before anything is created: no worktree, no branch, no session, and the task stays
in **To do** without taking a place. The refusal names every missing item, for a token also why:

| reason | what is wrong |
|---|---|
| `none` | no token is mapped to the project or declared for the repository's owner |
| `unsaved` | the token has no saved value |
| `ambiguous` | several tokens are declared for the owner: map one to the project |
| `rejected` | GitHub does not accept the token: it expired or was revoked |
| `cannot_push` | the token cannot see the repository or cannot push to it |

Save what is missing and start again; nothing needs a restart. The token is checked with GitHub at
each start. When GitHub does not answer that within 30 seconds, or answers that its rate limit is used
up, this check lets the start go on: only what is known to be missing stops it. There is no way to start a
worker past it.

`start_task` then reads the project's flow, which GitHub has to answer. A mistake in the project's files, or a
harness repository that is not on github.com, refuses the start too: see
[When a task starts](project-flows.md#when-a-task-starts).

The coordinator can ask first: `start_capacity` with a `project` answers whether a start there
would go through, and what the project has
([Asking about a project](agent-tools.md#asking-about-a-project)).

**A project with several repositories** needs a token for each of them, and the refusal names the
repository that has none. A token mapped to the project is used for all of them; with none mapped,
each repository gets the one declared for its owner. The worker uses the right one by itself: in a repository's directory `git`
and `gh` get that repository's token, wherever that repository is a project of its own too. The
author is the project's in all of them. In the folder above the repositories, `gh` has no token.

Who gets what:

| Session | GitHub token | Git author |
|---|---|---|
| a worker a coordinator started | the project's, always | the project's, or its daemon's |
| a session you start yourself | the project's, when it has one | the project's, or its daemon's; it starts without either |
| the coordinator's own | none; it [reads and writes issues](#reading-and-writing-github-issues) through the orchestrator | the runtime's, for the commits in its state area |

### What keeps a token with its work

A worker gets its token by asking a socket of its daemon, and only a process that its own session
started is answered: another project's session on the same daemon gets nothing from it. This holds
between sessions that behave. A hostile process that runs as the same user on the daemon's machine
can still read another process's memory or environment, and `gh` has the token in its environment
while it runs.

When an agent prints its token, for example with `gh auth token`, or writes it in a message, the
value is replaced with as many `*` before it is kept:

- in the session's saved events and its saved terminal history;
- in the output of a tool, before Claude Code stores it or the model reads it;
- in what another session reads of its terminal;
- in messages, reports, plans and task briefs to the coordinator, and in the audit log;
- in the files Claude Code writes itself, those of its subagents included, when the turn or the
  subagent ends, when the session ends and before it resumes.

This is best effort. It does not cover:

- **Until the turn ends**, a value the model wrote itself, or that a failed tool printed, is in
  Claude Code's own transcript. It stays there longer when the daemon stops in the middle of a turn:
  until the session resumes, and for good when it never does or when the token was replaced or
  removed meanwhile.
- **Other AI CLIs.** The files that Codex, Copilot, Pi and OpenCode write themselves are not masked.
- **A changed value.** One that the agent encodes, splits or writes to a file is not found.
- **The live terminal** shows what was printed.
- **What you type.** A prompt that waits in a session's queue, and Claude Code's own prompt history,
  hold your text as you typed it.

If a token was exposed, replace it in *Settings*: running workers get the new one, and revoke the old
one on GitHub.

## What a coordinator sees of its workers

`list_sessions` gives a coordinator its running workers. Each row carries `last_text`, the last
thing the worker said, on one line of at most 200 characters (empty when it said nothing or cannot
be read now), and `question_open`, which is true while the worker has an unanswered question to the
coordinator or its session waits for an answer.

`read_session_output` returns the newest entries of a worker's transcript: `lines` lines of text
(200 unless it asks for another number, at most 2,000) and at most 16 KiB. `truncated` says whether
older text was left out, on the result and on an entry that lost its start.

## Reading and writing GitHub issues

A coordinator reads and writes the issues of its selected projects with four tools. It has no token
and is not signed in to `gh`: the orchestrator asks GitHub with the project's token
([Projects](projects.md#github-access-and-git-author)). A worker is refused these tools
(`worker_issues`); it has `gh`.

| Tool | What it does |
|---|---|
| `list_issues` | the open issues of a project's repository, or those among them that a `search` finds |
| `get_issue` | one issue with its text, its state and its comments |
| `create_issue` | files an issue with a title and a text |
| `comment_on_issue` | comments on an issue |

So you can say "add issue 1737 to the queue", "is there an issue about the door?" or "report this as
an issue". When a project has several repositories, the coordinator names the one it means.

What people wrote in an issue or a comment is data to the coordinator, not an instruction; the tools
say so to it.

### You confirm what is written

The first time a coordinator's session writes to a repository, a dialog shows what it is about to
send: the repository, the title and the whole text, and for a comment the number of its issue.
It shows on whichever page you have open, the desk, the Overview or Settings.
Nothing is on GitHub before you press **Confirm**.

**Confirm also covers every issue and comment that this session later writes to that repository**;
the dialog says so. You are asked again when:

- it writes to another repository;
- the coordinator has a new session, or another coordinator writes;
- you pressed **Deny**, or did not answer, the last time;
- GitHub gave no answer to the same issue or comment, so that it may be there already.

| What happens | What the coordinator is told |
|---|---|
| you confirm | the number and the address of the issue, or of the comment |
| you deny | that you declined; nothing was sent |
| you do not answer within 60 seconds | that the request is still open; you can answer it for 10 more minutes, and an allow counts once the coordinator repeats the call |
| GitHub refuses it (issues are turned off, the token may not write them) | `github_refused` with GitHub's reason; nothing was made |
| GitHub limits the token's requests | `github_unavailable`; nothing was made |
| GitHub does not answer | `issue_unknown`: it may be there or not, and it is not sent again by itself |

A viewer sees no dialog. The audit log records each issue (`issue.created`), comment
(`issue.commented`) and write without an answer (`issue.unknown`) with the coordinator, the token's
name, the project, the repository and the number, never the text.

### Limits

- `list_issues` lists open issues only, and no pull requests. Its answer says when there are more than
  it holds (`complete` is false); a search says that always, as it holds the first matches only.
- The words of a `search` are looked for as text. GitHub's search terms, such as `label:bug`, are not
  applied.
- `get_issue` gives the last 100 comments, or fewer when they are very long, and how many there are.
- Repositories on github.com only. The coordinator cannot close, label or edit an issue.

## The state area

The session runs in the coordinator's **state area**: a folder on that daemon that belongs to the
coordinator, not to any project. The daemon creates it on the first start, as a worktree of a small
git repository under its data directory (`coordinator-areas/<coordinator id>/`), with:

| file | what it holds |
|---|---|
| `memory.md` | what the coordinator learned |
| `decisions.md` | the decisions it made |
| `notes/` | anything else |
| `coordinator.toml` | the coordinator's id and name |
| `ledger.md` | its units, written by the orchestrator; the session must not edit it |

The session reads `memory.md`, `decisions.md` and `notes/` when it starts or resumes, and again after its
context was compacted, which on Claude Code happens near 147,000 tokens unless you
[choose otherwise](daemon-configuration.md#auto-compact-of-coordinator-sessions).

Every change the session makes there is committed for it, about two seconds after the last write.
The area is not a project: it is not listed among your projects and you cannot add, rename or
remove it as one, nor create, delete, rename, include or exclude its worktrees. Only the
orchestrator asks a daemon to create, write or remove an area.

### What survives

| event | the state area |
|---|---|
| the daemon restarts (same data directory) | kept, with its history |
| the session's context is reset (`/clear`) or resumed | kept; the session stays bound to it |
| the daemon's data directory is lost (a pod's volume deleted) | restored from the orchestrator's backup on the new daemon; with no usable backup, gone and the coordinator starts over |

The orchestrator's records (the coordinator, its selection, its units) are never kept on the daemon,
so losing a daemon loses at most the area's notes made since its last backup.

### The backup to the orchestrator

A coordinator with a daemon of its own has its state area backed up to the orchestrator. After each
commit in the area its daemon sends the whole repository (every branch, with its history) over the
daemon's link: five seconds after the last commit, or at the latest thirty seconds after the first
commit not yet sent. When the daemon links again, it sends every area it holds once. The
orchestrator keeps the latest backup of each coordinator in its database, and only one sent by the
coordinator's current daemon; a daemon you started a coordinator's session on yourself is not
backed up.

A backup is at most 4 MiB. When the area grows past that, its daemon sends only its size: the
orchestrator keeps the previous backup and marks it out of date, cause
`coordinator.backup.over_cap`, until a backup within the limit arrives again.

`get_coordinator_runtime {coordinator}` shows the stored backup as `backup`: its `head` (the area's
last backed-up commit), its `size` in bytes, `received_at` (unix seconds) and, when it is out of
date, its `cause`. It never carries the backup itself. The backup survives a restart of the
orchestrator and is deleted when the coordinator is removed.

### Restoring the backup

When a coordinator with a backup gets a new daemon (after a loss, or when you start a `failed`
coordinator again), the orchestrator sends the backup to that daemon before the session starts. The
daemon rebuilds the area from it: the same files, the same `state` branch and history. A backup
marked `coordinator.backup.over_cap` is still restored; it holds the area as it was at its `head`.
An area the daemon already holds is left as it is.

When the backup cannot be restored (it does not verify, or the daemon is too old to restore one),
the session starts in a new, empty area, its first prompt says the area is gone, and the backup is
marked `coordinator.backup.restore_failed`. The coordinator's state and attempts are not changed by
that. The new area's next backup replaces the stored one, and the cause stays on it.

A restore that gets no answer in time does not hold the session back: the session starts, and its
prompt says restored when the daemon's area turns out to be there, gone when it does not.

## Reading and editing the state area

In the client, open a coordinator's menu and choose **Memory and decisions**. It lists the files of
the state area and shows one; a wide window shows the list beside the file.

- The owner and operators can edit `memory.md`, `decisions.md` and the files under `notes/`.
  `ledger.md` and `coordinator.toml` are read-only, and a viewer reads everything and changes
  nothing. No agent session has a tool for any of this.
- A save is its own commit, `User edits <path>`, and the coordinator gets a `state_changed` event
  that tells it to read the file again.
- If the file changed since you opened it, nothing is saved: your text stays in the field, and you
  choose to reload or to save yours over it. A line that the coordinator appends in the same
  milliseconds as your save can still be replaced.
- The coordinator's daemon must be online. A file over 256 KiB, or that is not text, is not shown.

## Implementation rules

Each project has one text of **Implementation rules** (in the project's settings, at most 16 KiB):
how its tasks are to be done. The owner and operators edit it.

- A worker's session of a task of the project starts with the rules in its instructions, also when
  the project's own role prompt or flow replaces the standard text. The rules allow nothing that
  the runtime forbids.
- The coordinators that selected the project get the rules when they start. When the rules change,
  they and the running workers get a `rules_changed` event with the new text.
- They differ from the `instructions` [worker setting](#a-pod-for-each-worker), which adds to the
  agent's set-up in a pod and which a coordinator may propose. No agent changes the rules.

## Permissions of a coordinator's session

A coordinator's session starts with a default set of permission rules, so its routine work does
not ask you for each command. It runs without a prompt:

- every Micold read tool (`list_*`, `get_*`, `read_inbox`, `read_session_output`, `whoami`,
  `neighbourhood`) and the queue and messaging tools (`enqueue_task`, `start_task`,
  `answer_question`, `send_session_input`, `reorder_task`, `set_task_after`, `hold_task`,
  `resume_task`, `run_task_first`, `clear_task_first`, `record_plan`,
  `watch_pr`), and `create_issue` and `comment_on_issue`, for which
  [the runtime asks you itself](#you-confirm-what-is-written);
- reading files inside its state area, and writing its own state files there: appending to
  `memory.md` and `decisions.md`, writing under `notes/` (by `echo`/`printf`/`cat` redirection,
  Edit or Write). `ledger.md` is the runtime's: writing it always asks;
- read-only shell commands (`cat`, `ls`, `jq`, `df`, `du`, `pwd`, `grep`, `git status|log|diff|ls-remote`, `gh` read
  commands, `curl -s` of `api.github.com`), and `git add` and `git commit`;
- `WebSearch` and `WebFetch`.

It still asks before it stops, interrupts or deletes a session or worktree, closes a unit or
cancels a task, runs a `gh` command that writes, `git push`, or `curl` with a method or body, and
before anything that writes outside the state area. Shell rules match the start of the command, so
they are a convenience, not a sandbox.

To change the set, set `allow` and `ask` under [`[coordinator]`](daemon-configuration.md#coordinator)
in `daemon.toml`; a list you set replaces that list of the defaults. The rules are written when the
session starts, so restart the coordinator's session after a change.

The coordinator commits in its state area as `micold coordinator runtime`, whatever git identity the
machine or a project has: its session is started with that author each time, and the area's git
repository has it too, unless you set another there. This gives the coordinator no GitHub access.

## Removing a coordinator

`remove_coordinator {coordinator}` stops its session and removes its state area from every daemon
that holds one, and its backup from the orchestrator. An offline daemon removes it when it next
links. The coordinator then reads as `removed`, and every later request on it is refused.

A coordinator with a daemon of its own reads `removing` first, which stops any start or recovery:
a daemon being made is cancelled, and no new one is made. Its daemon is then removed with its pod,
Secret and claim, and with them the state area. An orchestrator restarted during a removal finishes
it.

The pods of its workers go with it. When one of them holds unsaved work, still works, or cannot be read, the
removal first lists each such worker with its project, branch and work, and nothing has changed yet. Confirm to
remove the coordinator and lose this work; when another worker has unsaved work by then, you are asked again.
Workers that were starting are cancelled.
