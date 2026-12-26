#!/usr/bin/env bash
# Tell whether the daemon pods of the running local stack are restricted on the network (#3015, FR-015; `mise run
# local-stack-policy`). scripts/local-stack/local-stack.sh runs it at the end of a start and ignores its status.
#
# The release says whether the policy is on; then `helm test` tries it (deploy/helm/micold/templates/tests/daemon-policy-check.yaml).
# The last line is the answer, one of these (specs/3015-pod-network-policy/contracts/local-stack.md):
#   restricted                exit 0
#   turned off by the owner   exit 0, nothing is tried
#   not restricted            a warning, exit 1
#   the check did not work    a warning, exit 1: nothing is known
#
#   MICOLD_LOCAL_CONTEXT (kind-micold-local)  MICOLD_LOCAL_NAMESPACE (micold)  MICOLD_LOCAL_RELEASE (micold)
#   MICOLD_LOCAL_DATA_DIR (${XDG_DATA_HOME:-$HOME/.local/share}/micold/local-stack), which holds the owner's network-policy.yaml

set -uo pipefail
ctx="${MICOLD_LOCAL_CONTEXT:-kind-micold-local}"
ns="${MICOLD_LOCAL_NAMESPACE:-micold}"
release="${MICOLD_LOCAL_RELEASE:-micold}"
file="${MICOLD_LOCAL_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/micold/local-stack}/network-policy.yaml"

say() { echo "local-stack: $*"; }
unknown() { say "WARNING: the network check did not work, so it is not known whether daemon pods are restricted: $*" >&2; exit 1; }

# The values and not the policy object: a policy that somebody deleted is still on, and has to be warned about.
values="$(helm get values "$release" -n "$ns" --kube-context "$ctx" -a -o yaml 2>&1)" || unknown "$(tail -n 1 <<<"$values")"
enabled="$(awk '/^[^ ]/ { top = $1 } /^  [^ ]/ { sub_key = $1 }
  top == "networkPolicy:" && sub_key == "daemons:" && /^    enabled:/ { print $2 }' <<<"$values")"
case "$enabled" in
  true) ;;
  false) say "network       daemon pods are not restricted: turned off in $file"; exit 0 ;;
  *) unknown "the running stack is older than the setting; run mise run local-stack to update it" ;;
esac

out="$(helm test "$release" -n "$ns" --kube-context "$ctx" --timeout 1m 2>&1)" && { say "network       daemon pods are restricted (checked)"; exit 0; }
printf '%s\n' "$out" >&2
# The whole verdict: Helm prints the notes too, and they hold the command of the check, which has it in two parts.
case "$out" in
  *"NOT RESTRICTED: a daemon pod"*)
    say "WARNING: daemon pods are not restricted: one of them reached another pod. The policy is gone (start the stack again), your $file opens port 8080 of the pods, or the cluster's network does not enforce policies" >&2
    exit 1 ;;
esac
unknown "see the output above; mise run local-stack-policy tries again"
