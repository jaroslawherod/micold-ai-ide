#!/usr/bin/env bash
# #2274: every mise task whose script runs kind, kubectl, helm or kubeconform must declare that tool
# in its own `tools = {...}` line, so `mise run <task>` fetches it on a fresh checkout. A task that
# relies on the tool being on PATH fails with "kubectl: command not found" for anyone without it
# (`mise run local-stack-link` did, #2270). The scripts a task's `run` line names are scanned
# directly; a script one of them execs is not followed, since it needs only what its own mode uses.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
MISE="${MISE_TOML:-$ROOT/mise.toml}"
tools_list="kind kubectl helm kubeconform"
fail=0
while IFS=$'\t' read -r task script; do
  [ -f "$ROOT/$script" ] || continue
  tline="$(awk -v t="[tasks.$task]" '$0==t{f=1;next} /^\[/{f=0} f && /^tools *=/' "$MISE")"
  for tool in $tools_list; do
    # an invocation: the tool at the start of a command, after ; & | ( { ! ` or $(, not in a comment
    if grep -qE "(^|[;&|({!\`]|\\\$\()[[:space:]]*(! +)?$tool( |\$)" < <(grep -v '^[[:space:]]*#' "$ROOT/$script"); then
      if grep -qE "[{ ,/\"]$tool\"? *=" <<<"$tline"; then echo "ok: $task declares $tool"
      else echo "FAIL: task $task runs $tool (in $script) but its tools line does not fetch it"; fail=1; fi
    fi
  done
done < <(awk '/^\[tasks\./{gsub(/^\[tasks\.|\]$/,""); t=$0; next} /^\[/{t=""} t && /^run *= *"scripts\/[A-Za-z0-9_.-]+\.sh/{s=$0; sub(/^run *= *"/,"",s); sub(/[" ].*/,"",s); print t "\t" s}' "$MISE")
exit $fail
