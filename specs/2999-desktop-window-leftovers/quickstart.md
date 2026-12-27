# Quickstart: Remove what desktop windows left in the daemon

Cargo needs `export PATH="$HOME/.cargo/bin:$PATH"`; each command may go through `scripts/dev/build-lock.sh`.

## A. Automated

```bash
cargo test -p micold-orchestrator --test orchestrator protocol_senders
cargo test -p micold-orchestrator --test orchestrator old_settings_file
cargo test -p micold-orchestrator --test orchestrator ws_settings
cargo test -p micold-core --lib settings
cargo test -p micold-daemon --test connection unread_state
pnpm --filter @micold/client test -- DaemonSettings daemonSettings needsYou
```

All pass. Then prove the check bites: add `ProbeMessage,` to `ClientMsg`, run the first command, see
`no sender: ClientMsg::ProbeMessage`, and take it out again.

## B. By hand, on the kind stack

1. Settings › Daemons, one online daemon: *worktree guard* and *save terminal history*, no Notifications switch. Wide and narrow,
   light and dark, English and Polish.
2. Allow notifications, hide the page, let a session ask something: one browser notification and the *Needs you* mark.
3. Open a terminal of the same daemon in two browsers, type in both, resize one: both go on.
4. Restart a session: its history is there. Restart the daemon's pod: the session comes back.
5. Ask an agent to read another session's output and to send it a line: both work without a question.
