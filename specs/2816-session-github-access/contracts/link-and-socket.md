# Contract: daemon link and task socket

## Link

- `DaemonFacts.git_author`: whether `[git] config_file` has a non-empty `user.name` and `user.email`. A change is reported at once. An absent field reads as false.
- `WorkspaceProvision.access` and `WorkspaceHold`: see [data-model.md](../data-model.md). The daemon holds the grants before it creates or resumes the session. `WorkspaceHold` for a unit the daemon does not have is `NotFound` and holds nothing.
- `WorkOrder.for_another_project`: the work belongs to another project than the repository's own. The daemon uses the order's token and author for that work and does not remember the author for the repository's sessions with no order. An absent field reads as false.
- A hold is sent to the session of a root's running unit, else of the last one started there, whatever the state of the unit's work: the session may go on. One that meets a cut link or gets no answer is sent again, up to five times.
- After a restart the order is: location orders, workspace holds, then the project list that resumes sessions.
- A token change or removal reaches a workspace's grants by token name, as it reaches a location's today.

## Task socket

| Request | Task with one grant | Task with several |
|---|---|---|
| `get` | its token | `error`: run the command in a repository's directory |
| `get host/owner/name` | its token, as today | that repository's token, or `error` naming the repository |

Replies stay `token <value>` and `error <text>`. The host compares without case and a trailing `.git` is ignored.

The peer must descend from a session bound to the task, or be a git child the daemon registered. Any other peer gets `error this session has no access to that task`.
