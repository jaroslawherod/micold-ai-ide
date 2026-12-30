# Quickstart: "Send now"

## A. Automated

| What | Command |
|---|---|
| core rules | `mise run test-core` |
| daemon | `scripts/dev/build-lock.sh cargo test -p micold-daemon --test structured_input --test structured_input_saved` |
| N1 to N9 | `scripts/dev/build-lock.sh cargo test -p micold-orchestrator ws_send_now` |
| browser to daemon | `mise run client-e2e-real`, or after its export `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator -- --ignored send_now_e2e` |
| client | Jest and Playwright as `docs/development` describes; the spec is `apps/client/e2e/send-now.spec.ts` |

Expected: all pass. Cases and what each proves: [plan.md](plan.md), *Test strategy*.

## B. By hand, with the real Claude Code

On the local kind stack, in a structured session:

1. Ask the worker to run `sleep 60` and then `date`, as two commands. While it sleeps, send "Say hello first" and press **Send now**.
   Expected: the message shows as handed over; after the sleep it is in the transcript before `date` runs; the sleep ran to its end.
2. Again, with three messages and **Send all now**. Expected: all three in order, before `date`.
3. Again, with **Interrupt and send now**. Expected: the warning; after it, the turn is marked interrupted and the worker answers the message.
4. Again, with **Send now**, and stop the session during the sleep. Expected: the message is back, on hold, with the note; after a
   resume nothing is sent until you press.
5. Check the card at 390 px and wide, in the light and dark theme, against [contracts/ui.md](contracts/ui.md).
6. Restart the service, open the session while it is idle and press **Send now** on a waiting message. Expected: in the CLI's output
   `command_lifecycle` `queued` and `started` for it come before the first line of the answer (the assumption in [plan.md](plan.md)).
