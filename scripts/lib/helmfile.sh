# shellcheck shell=bash
# The one way a script installs something into a kind cluster (#2913): deploy/helmfile.yaml.gotmpl. Sourced; the
# caller sets ROOT.

# helmfile_sync <environment> <kube context> <release namespace> [helmfile arguments...]: install or upgrade the
# environment's releases. Useful arguments: `-l tier=cluster|fakes|app` (part of them), `--state-values-set
# name=value` (the state values the helmfile lists), `--set name=value` and `--values file` (over the chart values).
helmfile_sync() { helmfile_run sync "$@"; }

# helmfile_template <the same>: print what helmfile_sync would install; no cluster is asked or changed.
helmfile_template() { helmfile_run template "$@" --state-values-set capabilityChecks=false; }

helmfile_run() {
  local command="$1" environment="$2" context="$3" namespace="$4"
  shift 4
  helmfile --no-color -f "$ROOT/deploy/helmfile.yaml.gotmpl" -e "$environment" \
    --state-values-set "context=$context,namespace=$namespace" "$command" "$@"
}
