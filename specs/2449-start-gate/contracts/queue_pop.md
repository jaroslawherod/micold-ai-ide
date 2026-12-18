# Contract: `queue.sh pop <bot> --gate PASS|FAIL "<reason>"`

The capacity verdict comes from the caller (the agent read `start_capacity`); the script never computes it.

1. `--gate` is required: missing or malformed, `pop` exits 2 with usage and changes nothing (fail closed, as the script gate did).
2. The bot's own check `running < cap` runs first; at the cap `pop` prints the refusal and leaves the row `queued`.
3. `--gate FAIL "<reason>"` refuses with that reason; the row stays `queued`.
4. `--gate PASS` marks `next` as `starting` and prints it.
5. The `AUTOPILOT_QUEUE_GATE` hook and the call to `supervisor.sh gate` are removed.

Queue suite cases (`scripts/tests/autopilot-queue.test.sh`): one per rule above (missing flag, at cap, FAIL, PASS), replacing the `AUTOPILOT_QUEUE_GATE` cases.
