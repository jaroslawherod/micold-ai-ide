#!/usr/bin/env bash
# The mise tool pins of the tasks that make a kind cluster, or check one, must equal scripts/dev/install-kube-tools.sh's (CI's installer).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
fail=0
for task in local-stack e2e-kind local-stack-policy; do
  line="$(awk -v head="[tasks.$task]" '$0 == head {f=1;next} /^\[/{f=0} f && /^tools *=/' "$ROOT/mise.toml")"
  [ -n "$line" ] || { echo "FAIL: [tasks.$task] has no tools line"; exit 1; }
  tools="kind kubectl helm helmfile"
  [ "$task" != local-stack-policy ] || tools=helm
  for t in $tools; do
    want="$(grep -E "^${t^^}_VERSION=" "$ROOT/scripts/dev/install-kube-tools.sh" | cut -d= -f2 | tr -d v)"
    got="$(sed -nE "s/.*[{ ,]${t} *= *\"([^\"]+)\".*/\1/p" <<<"$line")"
    if [ "$got" = "$want" ]; then echo "ok: $task $t $got"; else echo "FAIL: $task $t mise=$got install-kube-tools=$want"; fail=1; fi
  done
done
exit $fail
