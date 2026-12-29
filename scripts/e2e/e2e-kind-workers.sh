# shellcheck shell=bash
# The release of the `workers` suite (#2915, specs/2915-worker-pods/quickstart.md B): workers in pods of their own on the crd
# backend, with the fake GitHub for their clones and their access. Sourced by scripts/e2e/e2e-kind.sh for the suite `workers`; uses
# its cluster, ns, install_chart (the helmfile environment `e2e-workers`), run_suite and note_rc. The rows are
# the tests of crates/micold-e2e/tests/workers:
#
#   W1  three places, one coordinator, three tasks: two pods with the worker limits, each with the project cloned and one session;
#       the third start is refused `no_capacity` naming 3, and no coordinator's pod holds a worker.
#   W2  a closed unit whose commits are pushed: pod, claim and Secrets gone, and the third task is announced once and runs.
#       Its pull request waits for a review: its pod stays; then somebody merges it on GitHub: its pod goes, with no close_unit.
#   W3  two places, one for the coordinator: a closed unit with an uncommitted file (#2968): its pod goes, its claim stays and the file
#       is named; its place runs another worker. Start session then waits for a place, and the same conversation goes on over the
#       file, until the owner discards it.
#   W4  a size no node has, then a full quota, then an image that never enrols (three instances): the task is in TODO each time
#       with the cause, and nothing is left.
#   W5  a worker's pod deleted, its claim kept: the uncommitted file is there and the same conversation goes on, nothing told.
#   W6  a worker's pod and claim deleted: the unit stopped, the task BLOCKED `workspace_lost`, one message, nothing left or made again.
#   W7  one worker fills its memory up to the worker limit: the coordinator and the other worker answer meanwhile and keep their pods.
#   W8  the coordinator's pod and claim deleted: the next session is told that the worker runs, and the worker is not touched; then
#       another image name in the template: the worker goes on in its own pod.
#   W9  a worker's pod deleted in the middle of its turn (#2995, specs/2814-kanban-phase-capacity/bugs/BUG-2995.md): `list_queue`
#       shows it idle and interrupted, its coordinator is told once, and the next prompt takes the mark away.
#   T1  the values of a project (#2996): the CRD and its rules, the limits in the template, and the reference on a worker's instance.
#   T2  a value written while a worker runs: its pod is left alone, and the next one has it.
#   T3  a worker runs out of memory while another is in its turn (specs/2996-coordinator-worker-tuning/quickstart.md, steps 1 to 4): one
#       message, a proposal that changes nothing until the user confirms it, then the same conversation in a larger pod; the
#       other worker ends its turn in its own.
#   T4  steps 5, 6, 7 and 10: the value and an open proposal over a restart of the orchestrator and the listener, a new worker with the
#       value, one above the largest limit, its removal, and the revert of that.
#   T5  step 11: no listener while a worker runs out of memory: it holds, and goes on in its larger pod once there is one.
#   T6  steps 8 and 9: the pod after a deleted one has the value in force; so has the one after a pod on a node whose kubelet is
#       stopped, while that one is still listed.
#   T7  the memory request beside the limit (#3110, specs/3110-memory-request/quickstart.md): both numbers of the template are in the
#       pods, and both that the user confirms are in the next worker's pod; the running ones are left alone.
#   T8  room is counted by the request: a full quota refuses a worker's next pod, and a smaller request that the user confirms starts it.
#
# CI runs T1 to T8 in a shard of their own, `workers2` (scripts/ci/ci-kube-shards.json).
#
#   F1  a project in another language with its own flow (#3060, specs/3060-project-flows/quickstart.md B2): from its issue to the merged
#       pull request in the order `micold-flow show` prints, with the default branch's check and reviewer although the worker changed
#       them on its branch; then, without the flow files, the light preset. Its model is a script that the fake GitHub answers by.
#
#   R1  from the pods of a coordinator, a worker and a daemon a user added: what the network policy names opens, and nothing else (#3015).
#   R2  the policy off, on and with an exception more, by `helm upgrade`: running pods follow and none restarts.
#   R3  the check (`helm test`): enforced, the policy deleted, the network not enforcing it, the target closed to everybody.
#
# R1 to R3 use the stand-ins of scripts/e2e/e2e-kind-outside.sh as addresses outside the cluster.
#
# A worker's CLI is signed out here, except in F1, and records no conversation, and without one nothing is resumed: W5 to W9 write
# the one it would have recorded (record_conversation of crates/micold-e2e/src/platform/mcp_tools.rs).
#
# The sessions namespace is this release's own: the ones before it may have left instances whose listener is gone.

wo_ns="$ns-workers"
# The chart that R2 upgrades the release from.
export MICOLD_E2E_CHART="$ROOT/deploy/helm/micold"
# shellcheck source=e2e-kind-outside.sh
. "$ROOT/scripts/e2e/e2e-kind-outside.sh"

wo_release() {
  install_chart e2e-workers --state-values-set "sessionsNamespace=$wo_ns" || return 1
  kubectl --context "kind-$cluster" -n "$ns" rollout status deployment/micold-listener --timeout=180s >/dev/null
}

say "installing with deploy/environments/e2e/workers.yaml: workers in pods of their own, three places"
workers_rc=0
if ! outside_up "$cluster" "$FAKE_IMAGE"; then
  workers_rc=1
elif wo_release; then
  sessions_ns="$wo_ns" run_suite workers || workers_rc=$?
else
  say "the workers release did not become ready; pods:" >&2
  kubectl --context "kind-$cluster" -n "$ns" get pods -o wide >&2 || true
  kubectl --context "kind-$cluster" -n "$ns" describe pods >&2 || true
  workers_rc=1
fi
outside_down "$cluster"
if [ "$workers_rc" -ne 0 ]; then
  mkdir -p "$log_dir"
  kubectl --context "kind-$cluster" -n "$wo_ns" get daemontemplates,daemoninstances,deployments,pods -o yaml >"$log_dir/workers-objects.yaml" 2>&1 || true
  kubectl --context "kind-$cluster" -n "$wo_ns" get events --sort-by=.lastTimestamp >"$log_dir/workers-events.txt" 2>&1 || true
  kubectl --context "kind-$cluster" -n "$ns" logs deployment/micold-orchestrator --all-containers --tail=600 >"$log_dir/workers-orchestrator.log" 2>&1 || true
  kubectl --context "kind-$cluster" -n "$ns" logs deployment/micold-listener --tail=300 >"$log_dir/workers-listener.log" 2>&1 || true
  note_rc "$workers_rc"
fi
