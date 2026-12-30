# Tools for the AI in your sessions

Micold gives each session tools to see the project and work with other sessions. You set nothing up. The
assistant asks before it changes anything, as its permission mode says.

| Tool | What it does |
|---|---|
| `whoami`, `list_worktrees`, `list_branches`, `list_sessions` | See the project and its sessions |
| `read_session_output` | Read another session's terminal |
| `neighbourhood` | The session's worktree, its parent, siblings and children |
| `create_worktree`, `create_session`, `start_session` | Start more work |
| `send_session_input`, `send_parent_input` | Type into another session |

## Parents and the default worktree

A worktree made by an assistant records its parent. The link is recorded before the session starts. A missing
link counts as the implicit `default` for a worktree with no recorded parent: the project folder.
The name `default` is reserved, so no worktree can be called that.

### Messaging the parent

`send_parent_input` types a text into a running session of the parent worktree.

A coordinator has its own tools for tasks, questions, issues and pull requests; see
[coordinators](coordinators.md).
