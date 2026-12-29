# Quickstart: validate the feature

Prerequisites: a trusted `mise.toml`; for part B the kind stack with one project and a coordinator, IMPLEMENT limited to 1.

## A. Tests

```sh
mise run test-core
mise run client-test
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator board
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator go_on
scripts/dev/build-lock.sh cargo test -p micold-daemon whoami
mise run api-types -- --check
```

Expected: all pass. The tests of the requirement table in [plan.md](plan.md) are among them.

## B. By hand

1. Start three tasks and let each record its plan. The first is in IMPLEMENT. The cards of the others say that they wait for a
   place in IMPLEMENT, at positions 1 and 2. (Auto-start may hold the third back; start it by hand.)
2. Read the plan answer of the third worker, then have it call `whoami`: both name position 2 ([contract](contracts/mcp-tools.md)).
3. End the first task. Within 5 seconds the second card is in IMPLEMENT and the third shows position 1, in two open windows.
   Within 60 seconds the second worker is in a turn. Type nothing.
4. Look at the board wide and narrow, light and dark, in English and Polish: the text wraps and shows its position.
