# Tool contract: `start_capacity`

Read-only, no arguments, any caller role, not gated. Creates nothing.

Result (JSON text):

```json
{"mode": "block", "cap": 3, "live_workers": 2, "live_coordinators": 1,
 "free_workers": 1, "admit": true, "reason": null}
```

- `admit` and `reason` are what `create_session` would answer for a worker with the same readings: `admit: false` carries the `reason` of the `no_capacity` refusal (`no_capacity: <reason>` in the error message).
- `mode` is the configured mode; in `warn` mode `admit` is still the decision's verdict (the mode only decides whether `create_session` refuses).
- A missing cgroup limit gives `cap: null`, `free_workers: null` and only the load check.
- Used by the coordinator skill and passed to `queue.sh pop <bot> --gate PASS|FAIL "<reason>"`.
