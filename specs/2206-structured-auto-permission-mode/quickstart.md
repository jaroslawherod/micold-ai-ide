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
6. SC-002: a task of routine edits and commands in an Auto session raises no permission card; an
   action the classifier blocks raises one. Record the result in the PR.
