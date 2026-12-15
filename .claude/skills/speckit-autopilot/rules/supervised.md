# The `supervised` argument

A trailing `supervised` argument (`/speckit-autopilot #<n> supervised`, as the `orchestrator-bot` supervisor mode
starts a run) marks the run as supervised. Drop the word before routing, and when the ledger
is created write `supervised: true` (a Markdown ledger: the literal line `- **Supervised**: yes` under **Kind**). `scripts/autopilot/supervised.sh`
matches it, and an escalation then ends the turn instead of blocking on a question.

Before the ledger exists a supervised run asks nothing: where [flows/choose.md](../flows/choose.md)
would ask, take the recommended flow and write the choice in the ledger's **Input** line when it
is created.

Who notifies: a supervised run sends no `PushNotification`; the supervisor sends the one notification for a batch of questions. An unsupervised run notifies as before.

The supervisor may restart a dead supervised run in its own worktree with `/speckit-autopilot resume`, and nudge or interrupt a stalled one (`supervisor.sh recover`); the run continues from its ledger as after any resume.

What the supervisor does when a supervised run stops: [supervisor-close-out.md](supervisor-close-out.md).

A run under an orchestrator bot is managed by its one worker end to end: the worker merges its own
PR on green (`wait-merge.sh <n>`, squash), confirms the issue is closed, marks the ledger done, then
sends its parent the `done` message of [messages.md](../schemas/messages.md): `result: merged`, `prs` with each PR number and
merge `sha`, `issue`. It runs `scripts/autopilot/schema.sh validate done <file>` first; the bot
answers an invalid one with `A <unit>: invalid <field>`. The bot does not merge for it.
