# Quickstart: prove it works

Prerequisites: the kind stack (`docs/development/kube-e2e.md`), `cargo` on `PATH`.

## Without a cluster

```bash
cargo test -p micold-core -- daemon_instance worker_tuning
cargo test -p micold-orchestrator --test listener_reconcile
cargo test -p micold-orchestrator --test orchestrator worker_tuning
```

Expected: all pass. The listener tests show that a settings change alone gives no action on a bound pod, and that a pod at the gate gets away from it while the rollout of its template waits.

## Delivery 1 on the kind stack (`micold-e2e`, `tests/workers/tuning.rs`)

1. Start a project with two workers; the second is in a long turn. The largest limit is double the start value.
2. The first allocates past its limit. Expected: one message with "out of memory" within 60 s; `get_worker_diagnostics` shows the peak and the limit.
3. Propose double. Expected: one question with the proposal; `kubectl get workersettings,pods -o json` is the same as before.
4. Confirm as the operator. Expected within 240 s: the first worker's pod has the new limit, the same conversation goes on, its uncommitted file is unchanged. The second worker's pod has the same UID and its turn ends.
5. Restart orchestrator and listener with another proposal open. Expected: the value is in force, the proposal is open.
6. Finish both workers; when their instances are gone, start a third. Expected: its pod has the confirmed limit.
7. After the user has asked for more in the chat, propose double again with `user_asked`. It is above the largest limit. Expected: open, with the limit named. Confirm: the next pod has it, the DaemonTemplate is unchanged.
8. Delete the pod of a worker that still has the older value. Expected: its replacement has the value in force from its first start.
9. A pod stuck `Terminating`, as on a lost node: with a newer value waiting, stop the kubelet of the worker's kind node (`docker exec <node> systemctl stop kubelet`) and delete the worker's pod with a grace period of 1 s.
   Expected within 60 s (the listener looks at the pods every 30 s), read with `kubectl`: the old pod is still listed as `Terminating`, a second pod has the value in force and no gate. Start the kubelet again; the conversation goes on in the second pod.
10. Remove the memory value of a project through a proposal, confirm, and revert that change. Expected: `spec.memory` is absent after the first and back after the second; both changes are listed, none as changed in the cluster.
11. Scale the listener to 0, let a worker with a larger value waiting run out of memory. Expected: the container is up again and no turn starts, also after 60 s; with the listener back, the conversation goes on in a new pod with the larger limit.

## Delivery 2 (`tests/workers/additions.rs`)

Confirm a script, a variable and one addition of each kind, then follow FR-035: script before the session and again after a container restart, variable and additions beside the
repository's own, `git status` in the worktree empty, a failing script with one message, a reverted addition missing on the next worker.

## Browsers

Playwright (`apps/client`): a proposal is shown, folded out, confirmed and declined, in the chat and under **Needs you**, in Chromium, Firefox and WebKit, wide and phone width, by keyboard; a replaced one changes nothing; a revert in the project settings; a viewer sees no buttons.

## Results

2026-12-28, at f4a26938f:

- Without a cluster: `cargo test -p micold-orchestrator --test orchestrator worker_tuning` has 90 passed, 1 ignored (it needs a browser).
- Without a cluster, at bd493a840 (with the two added assertions): `cargo test -p micold-core -- daemon_instance worker_tuning` has 143 passed, 0 failed; `cargo test -p micold-orchestrator --test listener_reconcile` has 52 passed, 0 failed.
- On kind, in the CI of PR #3103: `workers::tuning` t1 to t6 and `workers::additions` a1 passed.
- Browsers, in the same CI run: Chromium, Firefox and WebKit passed.
