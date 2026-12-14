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
  refute "no daemon sidecar in the orchestrator pod" "$work/pod.yaml" '^ +- name: daemon-[0-9]$'
  refute "no seed init container in the orchestrator pod" "$work/pod.yaml" '^ +- name: seed-[0-9]$'
else
  fail "pod mode renders ($(cat "$work/pod.err"))"
fi

if render side --set daemons.count=2; then
  check "sidecar mode (the default) keeps its sidecars" "$work/side.yaml" '^ +- name: daemon-1$'
  refute "sidecar mode renders no StatefulSet" "$work/side.yaml" '^kind: StatefulSet$'
else
  fail "sidecar mode renders ($(cat "$work/side.err"))"
fi

rejects "pod mode without link.enabled is refused" nolink 'daemons\.mode=pod needs link\.enabled' \
  --set daemons.mode=pod --set daemons.count=1
rejects "pod mode without the enrollment listener is refused" noenroll 'needs orchestrator\.enroll\.enabled' \
  --set daemons.mode=pod --set daemons.count=1 --set link.enabled=true --set link.tls.secret=lt --set orchestrator.ca.secret=ca
rejects "an unknown daemons.mode is refused" badmode 'daemons/mode' --set daemons.mode=bad

finish chart-daemon-pods
