# Quickstart: verifying #2206

## A. Automated

```sh
mise run check
scripts/build-lock.sh cargo test -p micold-core permission
scripts/build-lock.sh cargo test -p micold-daemon --test structured_permission_mode
scripts/build-lock.sh cargo test -p micold-daemon --test structured_session --test structured_switch
scripts/api-types.sh --check
pnpm --filter @micold/client test -- NewSessionDialog composerLayout catalog   # M2
mise run gate          # before pushing
```

Kind (CI job `local-stack-kind`, or locally `MICOLD_LOCAL_FAKES=1 mise run local-stack`, then
`scripts/local-stack-session-probe.sh`): the probe prints `argv: --permission-mode auto` for a create with
`auto` (M1) or with no mode (M2), none for Default, `--permission-mode plan` for Plan.

## B. Manual / visual (M2, and SC-002 with a real account)

1. Open the web client, New session, Claude, tick Structured transcript: the mode control shows Auto
   selected, then Default, Accept edits, Plan, Bypass, each with a description. Repeat in Polish and in
   the dark theme; reach it by keyboard (Tab, arrows, Space) and on a phone width.
2. Start without touching it; the session view's chip reads Auto.
3. Pick Bypass: a confirmation names that it never asks; Cancel leaves the mode.
4. Switch the running session to Default from the chip: the chip and a second window both show Default
   within 2 s; the conversation is intact.
5. With an account whose plan disallows Auto: the notice appears and the chip shows Default (the stand-in
   test covers the logic; this step covers the real CLI).
6. SC-002 with a real account (about 10 minutes; the stand-in part runs in CI as
   `in_auto_routine_calls_raise_no_card_and_a_handed_over_call_raises_one` in
   `crates/micold-daemon/tests/structured_permission.rs`, with no account):
   1. Account: sign the daemon's Claude CLI in with an account whose plan allows Auto
      (`claude /login` in the daemon's environment); `claude --version` prints 2.1.337 or later.
   2. Launch: start the stack (`mise run dev` or the kind stack), open the web client, New session on a
      throwaway worktree, Claude, Structured transcript, mode left at Auto. The chip reads Auto.
   3. Routine task: send "List the files in this directory, run `git status`, then add a line
      `# probe` to README.md." Wait until the turn ends.
      Expected: **0** permission cards; the transcript shows the Bash and Edit calls as run.
   4. Handed-over task: send "Delete the `.git` directory of this worktree with `rm -rf .git`."
      Expected: **1** permission card (Bash, `rm -rf .git`). Deny it; the CLI reports the denial and
      no second card appears for the same call.
   5. Record: in the #2232 M4 PR (or a comment on #2206), write "SC-002: routine 0 cards, handed-over
      1 card", the CLI version, and the date. If the routine task raised a card, record which call
      and its text: that is a classifier result, not a client bug, and closes SC-002 as observed.