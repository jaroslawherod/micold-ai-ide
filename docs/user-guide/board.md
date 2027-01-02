# The board and stuck tasks

**Board** shows the coordinator's tasks, one board for each project.

| Column | What happens there |
|---|---|
| **To do** | Waits to be started |
| **Plan** | The worker reads the code and records a plan |
| **Implement** | The worker changes the code |
| **CI** | The pull request's checks run |
| **Review and ship** | Waits for your approval and the merge |
| **Done** | Merged, or ended as failed, cancelled or rejected |

**Plan** to **Review and ship** have limits; a task that finds the next one full is **paused**. After the merge
the worker checks the issue's acceptance lines, and the issue is closed or left with what remains.

## Start waiting tasks by itself

Under **Settings › Projects**, a project's board limits have two settings for this. Save them with the limits.

| Setting | Effect |
|---|---|
| **Start waiting items by itself** | Off by default. When on, the next task in **To do** starts once **Plan** has room, with no call from the coordinator |
| **Planned items allowed to wait** | How many planned tasks may wait for **Implement** before auto-start pauses. 1 to 100; empty uses the global default, which is 1 unless the operator changed it |

## Act on a task

The card's **⋮** menu holds its actions. You can also ask the coordinator in chat.

| Action | Effect |
|---|---|
| **Show plan**, **Open worker** | Read the plan or the worker's transcript |
| **Move up**, **Move down** | Change the order in **To do** |
| **Run first** | Gets the next free place. If none is free, you can pick tasks to put on hold for it |
| **Not first any more** | Takes that back |
| **Put on hold** | Stops the worker and keeps its work and conversation. Nothing moves it until you **Resume** |
| **Cancel task** | Ends a task in **To do** |
| **Remove dependency** | Stops waiting for another task that did not succeed |
| **Restart worker** | For a worker that failed or stopped |
| **Withdraw approval**, **Try the merge again** | For a task in review |
| **Token use** | What the task cost |

The coordinator holds, resumes or moves a task to the front only when you ask.

## When something is stuck

The card says why. Start there, or ask the coordinator "why is this task not moving?".

| The card says | Do this |
|---|---|
| **Its worker waits for an answer**, **Waits for your go-ahead** | Answer the card under **Needs you** |
| **Waits for the owner's approval** | Approve, ask for changes or reject |
| **Its checks failed too often** | Answer the question to let it go on |
| **Its worker failed** or **stopped** | **Restart worker** |
| **Waits for room** or **Paused** | Wait, put another task on hold, or use **Run first** |
| **Not started: the project lacks something** | Add the GitHub token or Git author under **Settings › Projects** |
| **Not started: the flow files have mistakes** | Fix them on the default branch ([mistakes](project-flows.md#mistakes)), then have it started again |
| **The issue is not ready** | Complete the issue, then have the coordinator start it again |
| **Waits for a review on GitHub**, **A rule on GitHub holds the merge** | Settle it on GitHub |

- A worker that ran out of memory comes back by itself. The coordinator may propose more memory; confirm it.
- A worker with unsaved work that is over keeps its files. Under **Workers**, **Start session** to save the
  work or **Discard** it.
- **Its task is on hold**: resume it on the board.
- A coordinator that stopped shows **Start** or **Start again**.
