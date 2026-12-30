# Quickstart: 2904

## A. Automated

- `mise run test-core`: the rules (`board/dead.rs`, the random runs in `board/returns.rs`).
- `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator board`: stores and looks on a set clock.
- The same command with `messages::` and with `queue::` instead of `board`: the messages and `list_queue`.
- `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator dead_worker`: the way back with a real daemon.
- `cd apps/client && npm test -- board`: the card and the header.
- `cd apps/client && npm run e2e -- coordinator-board`: the menu at phone and desktop width, in the three browsers.

## B. By hand, on the kind stack

1. Set the IMPLEMENT limit of a project to 1, start one task and queue another whose plan is approved.
2. Stop the first worker's session. Its card is BLOCKED with *its worker stopped*, and its menu has **Restart worker**.
3. After 15 minutes the header says `0/1` and "1 without a place", then the second task enters: `1/1`.
4. Choose **Restart worker** on the first card. The mark goes within a minute, and the card says that it waits for a free place. Its
   worker is parked after its turn.
5. Finish the second task. The first takes the slot, and its worker is told to go on.
6. Look at the card and the header wide and narrow, light and dark, and as a viewer, who has no **Restart worker**.
