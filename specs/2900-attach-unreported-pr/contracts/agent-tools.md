# Contract: what agents see

No tool, argument, result field or event is added.

| Surface | After an attachment | After "only monitored" |
|---|---|---|
| `get_pr`, `list_prs` | as after `report_pr` | the pull request with its state and linked unit; `ready_to_close` as without this pull request |
| `list_queue` | as after `report_pr` | the task in IMPLEMENT |
| `worker_idle` | not sent for that turn end | sent as today, at most 30 s later |
| Worker's inbox | as after `report_pr` (`returned` on a failure) | nothing |
| Coordinator's notices of the pull request | as after `report_pr` | as for every monitored pull request |
| `report_pr` of it later | as today | the usual report |

The user guide (`docs/user-guide/agent-tools.md`) says:

- When a worker's turn ends with its task in IMPLEMENT and no report, the runtime looks for an open pull request on the task's branch and attaches it, as `report_pr` would. The worker should still report.
- A draft is only monitored: `get_pr` answers, the task stays, and it is attached at a later turn end once it is ready. A ready one that could not be attached is monitored in the same way until the next turn end.
- A background command of the worker does not hold this up; it ends with the session.
- Left as they are: a pull request on another branch or from a fork, one that another coordinator watches, a task with a reported open pull request (also one that came back from CI: report again), a task on hold, paused for a dependency or with an open question, a worker that is parked, stands at a prompt, was cut off in its turn or runs a background agent, and a branch that is the repository's default.
- `worker_idle` comes only when nothing was attached.
