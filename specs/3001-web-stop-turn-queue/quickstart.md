# Quickstart: check the feature

## A. Automated

```sh
scripts/dev/build-lock.sh cargo test -p micold-core --test main structured_input
scripts/dev/build-lock.sh cargo test -p micold-daemon --test structured_input
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator ws_turn_queue
scripts/dev/api-types.sh --check
pnpm --filter @micold/protocol test
pnpm --filter @micold/client test
pnpm --filter @micold/client web:export:mock && pnpm --filter @micold/client e2e turn-queue geometry
```

## B. Visual pass (1280 and 390 px, light and dark; the mock)

1. A turn in progress: strip with **Stop**; press it: "Stopping…"; the overdue notice; the interrupted line.
2. Three waiting messages, one long, one with two pictures: card, edit in place, the composer still whole. The same on the coordinator desk.
3. On hold with the agent running, and with it stopped.
4. A cut permission request, its dialog at the end of the text.
5. As a viewer: no control in 1 to 3, **Show all of it** in 4.

Compare with `mockups/turn-and-queue.html`.

## C. By hand, on the kind stack (`mise run local-stack`)

1. Ask for a long answer; send two more messages; edit the first, remove the second. Wait: only the edited one is answered.
2. Ask for a long answer, send one more, press **Stop**. The transcript says so; the message waits on hold. Send a correction: it is
   answered. Press **Send queued**: the waiting one is answered. Reload: the interrupted line is still there.
3. In Default mode ask for one new file of about 100 KB (a preview holds 64 KiB, `PREVIEW_BYTES`); open the whole input on the card;
   allow it.
