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

### Result (close, 2026-12-31)

**§B was not run.** The close unit's machine has no signed-in Claude Code (`claude auth status`: `loggedIn: false`), no
container runtime and no kind stack. Nothing below is a run with a real model.
The user accepted closing the feature this way on 2026-12-31; T040 stays unticked.

| Step | What stands in for it |
|---|---|
| 1 | N1 in `ws_send_now`, and `send_now_e2e` (browser, orchestrator, daemon, stand-in CLI) |
| 2 | N2 in `ws_send_now` |
| 3 | N9 in `ws_send_now`, the US3 cases of `send-now.spec.ts` (mock), probes S-8, S-11, S-12 of [research.md](research.md) |
| 4 | N6 in `ws_send_now`, probe S-14 |
| 5 | `ui-review` of M2 and M3, on the mock service |
| 6 | Probe S-15: the real CLI (2.1.358) against a stub of the model API reports `queued` and `started` before the answer |

`send_now_e2e` was run on 2026-12-31 on a fresh web export of `963900a12`. It failed first: its row assertion predated
M3's menu on the handed-over row, and CI does not run it. With the assertion fixed it passed.
