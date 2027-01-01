# Sessions of your own

You do not need a coordinator to work with an agent. **All sessions** shows every project, worktree and
session.

1. **Add project**.
2. On the project, **New worktree**: a new branch, an existing one, or a GitHub issue.
3. On the worktree, **New session in**: pick an agent or **Terminal**, add a first prompt and press **Start**.

Sessions keep running when you close the browser. **Needs you** marks one that waits for you. **Show changes**
on a worktree shows its diff; comment on lines and **Send to session**. **Side by side** shows two terminals.
**Settings** holds your account, the theme and language, projects and tokens.

If a session reports `Not logged in`, or nothing comes online, ask your administrator.

## Interrupt the agent

A message that cannot wait has **More actions → Interrupt and send now**. It cancels the running command, which may
lose unfinished work, and the agent gets that message next.

## Slash commands

While the message box holds only `/` and a name, a list shows the session's own commands and skills whose
name or alias starts with it: skills first, then custom commands, then Claude Code's built-in ones, each
with its kind and, when known, its description. The arrow keys move the highlight, **Enter** or **Tab** (or
a click) fills `/<name> `, **Escape** closes the list, and text that matches nothing is sent as written.
`/model` and `/effort` are left out: the message box handles them itself.

A command that needs Claude Code's terminal (`/config`, `/mcp`, `/agents`, `/login`, `/logout`, and any
the session marks so) is listed with the reason and is not sent.

Each session has its own list, which updates without a reload when the session reports a new one, such as
after a restart with other skills. Until it has reported one, the list holds `/clear`, `/compact`,
`/context`, `/init`, `/usage` and the terminal commands above.
