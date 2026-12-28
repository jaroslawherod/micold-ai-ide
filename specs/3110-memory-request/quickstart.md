# Quickstart: prove it works

## Without a cluster

```bash
cargo test -p micold-core -- daemon_instance worker_tuning worker_resize
cargo test -p micold-orchestrator --test listener_reconcile
cargo test -p micold-orchestrator --test orchestrator worker_tuning
bash scripts/tests/chart-listener.test.sh
pnpm --filter @micold/client test
```

Expected: all pass. The two hash tests hold the values of main, so an upgrade replaces no pod (SC-006). One test goes over every combination of template, project values and allowed range (SC-003, SC-004).

## In a browser (`mise run client-e2e-real`)

A real orchestrator and daemon. The user confirms a proposal for the limit and one for the request, in this order, and sees both values, both changes and the request that follows before that.

## On kind (`micold-e2e`, `tests/workers/tuning.rs`)

The worker entry of the suite has 1536Mi; the smallest allowed value is 1Gi.

**T7, two numbers in one pod**

1. Patch the template: coordinator 1Gi with a limit of 1536Mi, worker 1Gi with a limit of 1536Mi. Start a crew and a worker. Expected: both pods have these two numbers.
2. Put the template back to equal numbers, start another worker. Expected: 1536Mi twice, and `memory_request` has the source `memory_limit`.
3. The user asks for both; the coordinator proposes `memory_request` 1Gi and `memory` 3Gi. Expected: two open proposals; the pods are the same as before. A proposal of 2Gi for the request is refused with `above_memory_limit`, also with the 3Gi open.
4. Confirm the limit, then the request. Expected: the second one is still open after the first; the running worker's pod has the same UID.
5. Start a worker. Expected: its pod requests 1Gi and is limited to 3Gi.

**T8, room is counted by the request**

A `ResourceQuota` on `requests.memory` holds what the running pods have. A `LimitRange` beside it gives the init containers a default, because they name no memory and the quota refuses such a pod.

1. Confirm a limit of 3Gi, so that the request is 3Gi too, and delete the pod of a running worker. Expected: the quota refuses the next one, the worker waits for room, and 3Gi is named.
2. Confirm a request of 1Gi. Expected: without another action the worker goes on in a pod with 1Gi and 3Gi, and no other pod was replaced.

Both fail without this feature: the template of step T7.1 is refused, and `memory_request` is no setting.

## By hand

`ui-review` at its four variants for the settings group and the card; screenshots before and after go in the pull request.
