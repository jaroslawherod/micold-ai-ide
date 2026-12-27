# The `supervised` argument

A trailing `supervised` argument (`/speckit-autopilot #<n> supervised`, as the `coordinator` supervisor mode
starts a run) marks the run as supervised. Drop the word before routing, and when the ledger
is created write `supervised: true` (`schema.sh new ledger` takes `supervised=true`). `scripts/autopilot/supervised.sh`
matches it, and an escalation then ends the turn instead of blocking on a question.

Before the ledger exists a supervised run asks nothing: where [flows/choose.md](../flows/choose.md)
would ask, take the recommended flow and write the choice in the ledger's `input` field when it
is created.

Who notifies: a supervised run sends no `PushNotification`; the supervisor sends the one notification for a batch of questions. An unsupervised run notifies as before.

The supervisor may restart a dead supervised run in its own worktree with `/speckit-autopilot resume`, and nudge or interrupt a stalled one (`supervisor.sh recover`); the run continues from its ledger as after any resume.

What the supervisor does when a supervised run stops: [supervisor-close-out.md](supervisor-close-out.md).

A run under a coordinator is managed by its one worker end to end: the worker merges its own
PR on green (`wait-merge.sh <n>`, squash), confirms the issue is closed, marks the ledger done, runs
`handoff-check.sh <ledger> --close` for the `tokens` and `wall` lines of its message, then
sends its parent the `done` message of [messages.md](../schemas/messages.md): `result: merged`, `prs` with each PR number and
merge `sha`, `issue`. It runs `scripts/autopilot/schema.sh validate done <file>` first; the bot
answers an invalid one with `A <unit>: invalid <field>`. The bot does not merge for it.

**One issue per milestone (#2607).** A supervised unit continues to the next milestone only when it
is covered by the same issue. When the next milestone belongs to another issue, the unit sends
`done` for its own issue and stops: the bot starts the next issue in a new worktree. Milestones are
cut fewer and larger ([milestones](../tasks/milestones.md) rules 9 to 11), so one issue is usually one or
few PRs.

**Remove your own worktree after `DONE`.** Once the `done` message is sent, and the PR is merged
(a unit with no PR, such as a plan or docs unit, needs none), the issue is closed (an epic left open
for later milestones does not block it) and the worktree is clean (`git status --porcelain` empty,
nothing unpushed), call `delete_worktree` on your own worktree with `stop_sessions: true`; a session
may delete its own worktree, and this ends your session, so it is your last action. Do not delete
with an open, red or unmerged PR, a dirty tree or an open `open_items`. If the call returns
`needs_confirmation` and nobody answers, the session survives: leave the worktree and send the bot
one more line, `worktree left: delete needs confirmation`. The `DONE` text says `removing own
worktree` so the bot knows to expect either outcome. The bot's *Cleanup of done units* stays the fallback.
