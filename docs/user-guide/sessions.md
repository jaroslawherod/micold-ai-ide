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

A long transcript opens on its newest entries. **Show earlier entries**, at the top, loads older ones.

## The message box

Under a session's transcript, and under a coordinator's chat, the message box has one row:

- **Attach pictures** (the paperclip): PNG, JPEG, GIF or WebP, up to 3.75 MB each, 20 and 9 MB in one message.
  You can also drag files onto the chat, or paste them with **Ctrl+V** (**Cmd+V** on macOS). Remove one before
  sending with the cross on its name.
- **Slash commands** (`/`).
- The **indicator**: the model, the permission mode when it is not Default, and how much of your Claude plan is
  used. Press it for:
  - **Model**: Default, one of the agent's models, or **Other model…** to type a name.
  - **Effort**: how long the model thinks, from Low to Max, or the agent's Default.
  - **Mode**: what the agent may do without asking. **Bypass** asks you to confirm first.
  - **Large editor**.
  - Each plan window with when it resets, and this session's tokens and cost.
- **Stop**, while the agent works, and **Send**.

`/model` and `/effort` open those choices; with a name or level (`/effort high`) they pick it.

A sent message lists the names of its pictures, also after a reload. A file that is not attached says why. An agent
that takes no pictures refuses the message; remove them and send again.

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
