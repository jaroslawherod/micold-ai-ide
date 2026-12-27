#!/usr/bin/env bash
# The client-side boundary of daemon provisioning (#1957, FR-025, FR-026, D16). Provisioning lives
# only in the orchestrator, so this fails when:
#
#   1. `apps/client` or `packages/protocol` names a cluster client, `kubectl` or `kubeconfig`
#      (the i18n strings, which tell a person a command to type, are not code and are skipped);
#   2. a crate other than the orchestrator crates (micold-core, micold-orchestrator, micold-e2e)
#      refers to `fleet::provisioning`;
#   3. the provisioning code still carries a container, SSH, upload, host-key or `public_key` name
#      of the kinds the desktop app provisioned;
#   4. the provisioning code imports `micold_core::fleet::{sandbox,ssh,provision,kube}`, the modules #2492
#      removes, or any of them through `crate::` or a bare `use`.
#
# Exit 0: clean. Exit 1: each hit is printed as `file:line: text`. CHECK_ROOT overrides the root.

set -uo pipefail

ROOT="${CHECK_ROOT:-$(git -C "$(dirname "$0")" rev-parse --show-toplevel)}"
cd "$ROOT" || exit 2
hits=0

# report <label> — read `file:line:text` lines on stdin, print them and count them.
report() {
  local label="$1" line
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    echo "${line:0:200}"
    echo "  ^ $label" >&2
    hits=$((hits + 1))
  done
}

# Search <pattern> in the given paths (missing ones are skipped); lines as `file:line:text`.
search() {
  local pattern="$1"
  shift
  local paths=() path
  for path in "$@"; do [ -e "$path" ] && paths+=("$path"); done
  [ ${#paths[@]} -gt 0 ] || return 0
  grep -rnE -I --exclude-dir=node_modules --exclude-dir=target --exclude-dir="dist*" --exclude-dir=.expo --exclude-dir=test-results --exclude-dir=playwright-report --exclude-dir=i18n \
    -- "$pattern" "${paths[@]}" || true
}

orchestrator_crates='micold-core micold-orchestrator micold-e2e'
provisioning_code=(
  crates/micold-orchestrator/src/fleet/provisioning
  crates/micold-core/src/fleet/provisioning
)

# 1. No cluster client in a client build.
report "a client build must only call the orchestrator (FR-025)" \
  < <(search 'kubectl|kubeconfig|@kubernetes/|client-node|kube-rs|kube::' apps/client packages/protocol)

# 2. Only orchestrator crates use the provisioning module.
for crate in crates/*/; do
  name="$(basename "$crate")"
  case " $orchestrator_crates " in *" $name "*) continue ;; esac
  report "$name is not an orchestrator crate (FR-025)" \
    < <(search 'fleet::(\{[^}]*)?\bprovisioning\b' "$crate")
done

# 3. No leftover container, SSH, upload or host-key provisioning names.
report "a removed provisioning kind or step (D16)" \
  < <(search 'Ssh|ssh_|_ssh|[Hh]ost_?[Kk]ey|[Pp]ublic_?[Kk]ey|[Uu]pload|Kind::Container|container_runtime|podman' \
    "${provisioning_code[@]}" packages/protocol/src)

# 4. No import of a removed module under the provisioning code.
report "the pod path imports a removed module (FR-026)" \
  < <(search '(micold_core|crate|super)::(fleet::)?(\{[^}]*)?\b(sandbox|ssh|provision|kube)\b|\buse (sandbox|ssh|provision|kube)::' \
    "${provisioning_code[@]}" crates/micold-orchestrator/tests crates/micold-e2e/tests \
    | grep -E '/provisioning[/_.]|provisioned' || true)

if [ "$hits" -gt 0 ]; then
  echo "no-client-provisioning: $hits violation(s)" >&2
  exit 1
fi
echo "no-client-provisioning: clean"
