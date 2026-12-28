# Contract: what agents see

No tool, argument or result field is added. One event is added to a worker's inbox.

| Surface | A ready pull request was found | A draft was found |
|---|---|---|
| `get_pr`, `list_prs` | the pull request with its state and linked unit; `ready_to_close` as without it | the same |
| `list_queue` | the task in IMPLEMENT, as before | the same |
| Worker's inbox | `unreported_pr`, once per pull request; it wakes the worker | nothing |
| `worker_idle` | when the worker still does nothing 30 s after `unreported_pr`, and at every later unfinished turn end | as today, at most 30 s later |
| Coordinator's notices of the pull request | as for every monitored pull request | the same |
| `report_pr` of it later | the usual report | the usual report |

`unreported_pr`, subject "your pull request is not reported", body:

```json
{ "task": "<id>", "repository": "<label>", "number": 5,
  "next": "call report_pr with this repository and number when your work is finished; until then the task stays in IMPLEMENT and nothing is merged. Go on when it is not finished: this is said once" }
```

The user guide (`docs/user-guide/agent-tools.md`) says:

- When a worker's turn ends with its task in IMPLEMENT and no report, the runtime looks for an open pull request on the task's branch and monitors it: `get_pr` answers. It never moves the task, makes a draft ready or merges it; only a report does.
- A worker with a ready one gets `unreported_pr` once for each pull request, also after new commits; a draft sends it nothing. When it does not react, `worker_idle` tells the coordinator.
- Left as they are: a pull request on another branch or from a fork, one that another coordinator watches, a task with a reported open pull request (also one that came back from CI: report again), a task on hold, paused for a dependency or with an open question, a worker that is parked, stands at a prompt, was cut off in its turn or runs a background agent, and a branch that is the repository's default.
