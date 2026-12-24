#!/usr/bin/env bash
# scripts/checks/no-client-provisioning.sh (#1957 T048, FR-025, FR-026, D16): the repository passes, and
# each kind of violation is found in a fixture while a clean fixture passes.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/checks/no-client-provisioning.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0

ok() { printf 'ok    %s\n' "$1"; }
fail() { failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }

# A clean fixture: write it, then break one thing per case.
fixture() {
  local fx="$work/$1"
  rm -rf "$fx"
  mkdir -p "$fx/apps/client/src/i18n" "$fx/packages/protocol/src" "$fx/crates/other/src" \
    "$fx/crates/micold-core/src/orchestrator/provisioning" \
    "$fx/crates/micold-daemon/src/orchestrator/provisioning" "$fx/crates/micold-daemon/tests"
  echo 'export const a = 1;' >"$fx/apps/client/src/app.ts"
  echo '{"hint": "run kubectl exec to sign in"}' >"$fx/apps/client/src/i18n/en.json"
  echo 'export const b = 2;' >"$fx/packages/protocol/src/api.ts"
  echo 'fn c() {}' >"$fx/crates/other/src/lib.rs"
  echo 'use micold_core::orchestrator::provisioning::Kind;' >"$fx/crates/micold-daemon/src/orchestrator/provisioning/pod.rs"
  echo 'pub struct Kind;' >"$fx/crates/micold-core/src/orchestrator/provisioning/mod.rs"
  echo "$fx"
}
run() { CHECK_ROOT="$1" "$SCRIPT" >"$work/out" 2>"$work/err"; }
expect_hit() { # <fixture> <text found in the report> <label>
  run "$1"; local rc=$?
  if [ "$rc" = 1 ] && grep -q -- "$2" "$work/out"; then ok "$3"; else fail "$3 (rc=$rc)"; fi
}

fx="$(fixture clean)"
run "$fx"; rc=$?
[ "$rc" = 0 ] && ok "a clean fixture passes (kubectl in an i18n string is not code)" || fail "clean fixture (rc=$rc)"

fx="$(fixture kubectl)"
echo 'exec("kubectl get pods");' >"$fx/apps/client/src/run.ts"
expect_hit "$fx" 'apps/client/src/run.ts' "kubectl in the web client is a hit"

fx="$(fixture kubeconfig)"
echo '{"dependencies": {"@kubernetes/client-node": "1"}}' >"$fx/packages/protocol/package.json"
expect_hit "$fx" 'packages/protocol/package.json' "a cluster client dependency in packages/protocol is a hit"

fx="$(fixture client-crate)"
echo 'use micold_core::orchestrator::provisioning::Kind;' >"$fx/crates/other/src/lib.rs"
expect_hit "$fx" 'crates/other/src/lib.rs' "a non-orchestrator crate using the provisioning module is a hit"

fx="$(fixture ssh)"
echo 'pub struct SshSettings;' >"$fx/crates/micold-core/src/orchestrator/provisioning/ssh_settings.rs"
expect_hit "$fx" 'ssh_settings.rs' "an SSH name in the provisioning code is a hit"

fx="$(fixture public-key)"
echo 'export type Host = { public_key: string };' >"$fx/packages/protocol/src/host.ts"
expect_hit "$fx" 'packages/protocol/src/host.ts' "a public_key name in packages/protocol is a hit"

fx="$(fixture removed-import)"
echo 'use micold_core::sandbox::Runtime;' >>"$fx/crates/micold-daemon/src/orchestrator/provisioning/pod.rs"
expect_hit "$fx" 'provisioning/pod.rs' "an import of micold_core::sandbox in the pod path is a hit"

fx="$(fixture grouped-import)"
echo 'use crate::{kube::clone::CloneTarget, protocol::hashing::sha256_hex};' >>"$fx/crates/micold-daemon/src/orchestrator/provisioning/pod.rs"
expect_hit "$fx" 'provisioning/pod.rs' "a grouped import of the removed kube module is a hit"

fx="$(fixture grouped-provisioning)"
echo 'use micold_core::orchestrator::{audit, provisioning};' >"$fx/crates/other/src/lib.rs"
expect_hit "$fx" 'crates/other/src/lib.rs' "a grouped import of the provisioning module by a client crate is a hit"

fx="$(fixture kube-settings)"
echo 'use micold_core::kube_settings::Settings;' >>"$fx/crates/micold-daemon/src/orchestrator/provisioning/pod.rs"
run "$fx"; rc=$?
[ "$rc" = 0 ] && ok "micold_core::kube_settings is not the removed kube module" || fail "kube_settings (rc=$rc)"

# The real repository.
CHECK_ROOT="$ROOT" "$SCRIPT" >"$work/out" 2>"$work/err"; rc=$?
[ "$rc" = 0 ] && ok "this repository is clean" || { fail "this repository has violations (rc=$rc)"; cat "$work/out" "$work/err"; }

[ "$failures" = 0 ] || { echo "$failures failure(s)"; exit 1; }
