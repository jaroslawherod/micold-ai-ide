# Tools for the AI in your sessions

Micold gives each session a small tool server, so an assistant can see the project and work with other
sessions. You do not set anything up. Claude Code reports its sub-agent runs; the other CLIs do not.

## Read tools

| Tool | What it answers |
|---|---|
| `whoami` | Which session is asking, its project, worktree and AI CLI |
| `list_worktrees`, `list_branches` | The worktrees and branches of the project |
| `list_sessions`, `get_session`, `list_resumable_sessions` | Sessions and their state |
| `read_session_output` | The latest lines of another session's terminal |
| `neighbourhood` | The session's own worktree, its parent, siblings and children |
| `start_capacity` | Whether one more session can start now |

## Change tools

| Tool | What it does |
|---|---|
| `create_worktree` | Creates a worktree for a branch, a ticket or a GitHub issue, optionally with its session |
| `rename_worktree` | Renames a worktree in the sidebar |
| `adopt_worktree` | Gives a worktree a parent, after you allow it |
| `create_session`, `start_session` | Creates or starts a session; you can choose model, effort and permission mode |
| `send_session_input` | Types into another session |
| `send_parent_input` | Types into the parent's session |
| `report_review_comment` | Reports what happened to a review comment you sent |

A coordinator's tools (tasks, questions, issues, pull requests) are described in
[coordinators](coordinators.md).

## Parents and the default worktree

A worktree made by an assistant records the worktree that made it as its parent. A session in the project
folder (`default`) makes `default` the parent. The link is recorded before the session starts.
The name `default` is reserved: no worktree can be called that. A missing link counts as
the implicit `default` for a worktree with no recorded parent. Only an assistant in the project folder can
change a parent, with `adopt_worktree`.

### Messaging the parent

`send_parent_input` takes only the text. It types it into a running session of the parent worktree and
reports which session it reached.

## Permissions

The assistant asks you before anything that changes things, as your AI CLI's permission mode says. Some
actions, such as writing to GitHub the first time, open a dialog in Micold.

## From the shell: the `micold` command

A connected assistant can call the same tools from its shell, to filter long answers:

```sh
micold tools
micold call list_sessions | grep label
```

Exit status `0` is success, `1` a refusal or error, `3` means a dialog is still open: repeat the call with
the `confirmation_id` given.
