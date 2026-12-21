#!/usr/bin/env bash
# The daemons in pods of their own (#2456): daemons.mode=pod renders a StatefulSet with a PVC per
# pod, the link and enrollment wiring, and no sidecar; the sidecar mode is unchanged; the
# prerequisites fail the render with a message. Skips without helm.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
# shellcheck source=lib/chart-render.sh
. "$ROOT/scripts/tests/lib/chart-render.sh"

POD=(--set daemons.mode=pod --set daemons.count=2 --set link.enabled=true --set link.tls.secret=lt
  --set orchestrator.ca.secret=ca --set orchestrator.enroll.enabled=true
  --set daemons.image=example/daemon:1 --set daemons.enroll.tokenSecret=tok
  --set daemons.enroll.caSha256=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef)

if render pod "${POD[@]}"; then
  check "a StatefulSet <release>-daemon" "$work/pod.yaml" '^kind: StatefulSet$'
  check "with daemons.count replicas" "$work/pod.yaml" '^  replicas: 2$'
  check "a PVC per pod from volumeClaimTemplates" "$work/pod.yaml" '^  volumeClaimTemplates:$'
  check "the pod dials the link Service over the cluster" "$work/pod.yaml" 'value: "https://micold-orchestrator-link\.micold\.svc:8443"'
  check "the pod enrolls at the enrollment Service" "$work/pod.yaml" 'https://micold-orchestrator-enroll\.micold\.svc:8444'
  check "the name comes from the ordinal" "$work/pod.yaml" 'SEED_NAME="local-\$n"'
  check "the daemons.resources default is the container's" "$work/pod.yaml" '^ +memory: 8Gi$'
  refute "the start gate stays at the daemon's default unless set (#2449)" "$work/pod.yaml" '^ +- name: SEED_START_GATE_MODE$'
  refute "the load limit stays at the daemon's default unless set (#2778)" "$work/pod.yaml" '^ +- name: SEED_START_GATE_MAX_LOAD$'
  refute "no daemon sidecar in the orchestrator pod" "$work/pod.yaml" '^ +- name: daemon-[0-9]$'
  refute "no seed init container in the orchestrator pod" "$work/pod.yaml" '^ +- name: seed-[0-9]$'
else
  fail "pod mode renders ($(cat "$work/pod.err"))"
fi

if render gate "${POD[@]}" --set daemons.startGateMode=warn --set-string daemons.startGateMaxLoad=1000000.0; then
  check "daemons.startGateMode seeds the daemon's start gate (#2449)" "$work/gate.yaml" '^ +- name: SEED_START_GATE_MODE$'
  check "daemons.startGateMaxLoad seeds the daemon's load limit (#2778)" "$work/gate.yaml" '^ +- name: SEED_START_GATE_MAX_LOAD$'
else
  fail "pod mode with startGateMode renders ($(cat "$work/gate.err"))"
fi

if render side --set daemons.mode=sidecar --set daemons.count=2 --set-string daemons.startGateMaxLoad=1000000.0; then
  check "sidecar mode (selected) keeps its sidecars" "$work/side.yaml" '^ +- name: daemon-1$'
  check "a sidecar's seed gets daemons.startGateMaxLoad (#2778)" "$work/side.yaml" '^ +- name: SEED_START_GATE_MAX_LOAD$'
  refute "sidecar mode renders no StatefulSet" "$work/side.yaml" '^kind: StatefulSet$'
else
  fail "sidecar mode renders ($(cat "$work/side.err"))"
fi

rejects "pod mode without link.enabled is refused" nolink 'daemons\.mode=pod needs link\.enabled' \
  --set daemons.mode=pod --set daemons.count=1
rejects "pod mode without the enrollment listener is refused" noenroll 'needs orchestrator\.enroll\.enabled' \
  --set daemons.mode=pod --set daemons.count=1 --set link.enabled=true --set link.tls.secret=lt --set orchestrator.ca.secret=ca
rejects "an unknown daemons.mode is refused" badmode 'daemons/mode' --set daemons.mode=bad

# FR-019 (#2492 T022): the pod-mode values of the kind e2e share no volume between the orchestrator
# and a daemon pod, so a daemon never reads or writes the orchestrator's files.
if render e2e -f "$CHART/ci/e2e.yaml" -f "$CHART/ci/pod-mode.yaml"; then
  # volume_names <kind> <manifest>: the name of every entry under `volumes:` of the workload of that
  # kind, except an `emptyDir`, which every pod gets of its own (both pods have a `tmp`).
  volume_names() {
    awk -v kind="$1" '
      function flush() { if (cur != "" && !empty) print cur; cur = ""; empty = 0 }
      /^---/ { flush(); want = 0; sect = 0 }
      $0 == "kind: " kind { want = 1 }
      want && /^      volumes:/ { sect = 1; next }
      want && sect && /^        - name: / { flush(); cur = $3; next }
      want && sect && /emptyDir:/ { empty = 1 }
      END { flush() }
    ' "$2" | sort -u
  }
  # The helper sees a shared volume: a manifest whose two specs both list `data` (a claim).
  printf 'kind: Deployment\n      volumes:\n        - name: data\n---\nkind: StatefulSet\n      volumes:\n        - name: data\n' >"$work/shared.yaml"
  if [ "$(volume_names Deployment "$work/shared.yaml")" = data ] && [ "$(volume_names StatefulSet "$work/shared.yaml")" = data ]; then
    ok "the volume reader finds a volume named in both specs"
  else
    fail "the volume reader finds a volume named in both specs"
  fi
  orchestrator_volumes="$(volume_names Deployment "$work/e2e.yaml")"
  daemon_volumes="$(volume_names StatefulSet "$work/e2e.yaml")"
  if [ -n "$orchestrator_volumes" ] && [ -n "$daemon_volumes" ]; then ok "both pod specs list volumes"; else fail "both pod specs list volumes (orchestrator: ${orchestrator_volumes:-none}; daemon: ${daemon_volumes:-none})"; fi
  # Names are local to a pod; what a volume points at is what can be shared: no claim, Secret or
  # ConfigMap may back both pods.
  backing_refs() {
    awk -v kind="$1" '
      /^---/ { want = 0 }
      $0 == "kind: " kind { want = 1 }
      want && /^ +(claimName|secretName):/ { print $2 }
      want && /^ +configMap:/ { cm = 1; next }
      want && cm && /^ +name:/ { print "cm:" $2 }
      want && !/^ +name:/ { cm = 0 }
    ' "$2" | sort -u
  }
  shared_refs="$(comm -12 <(backing_refs Deployment "$work/e2e.yaml") <(backing_refs StatefulSet "$work/e2e.yaml") | tr '\n' ' ')"
  if [ -z "$shared_refs" ]; then ok "no claim, Secret or ConfigMap backs a volume of both pod specs"; else fail "backing objects in both pod specs: $shared_refs"; fi
  shared="$(comm -12 <(printf '%s\n' "$orchestrator_volumes") <(printf '%s\n' "$daemon_volumes") | tr '\n' ' ')"
  if [ -z "$shared" ]; then ok "no volume name is in both the orchestrator and the daemon pod spec"; else fail "volumes in both pod specs: $shared"; fi
  check "the e2e pod-mode release has the daemon StatefulSet" "$work/e2e.yaml" '^kind: StatefulSet$'
  refute "the e2e pod-mode release has no test daemon sidecar" "$work/e2e.yaml" '^ +- name: test-daemon$'
else
  fail "the kind e2e pod-mode values render ($(cat "$work/e2e.err"))"
fi

finish chart-daemon-pods
