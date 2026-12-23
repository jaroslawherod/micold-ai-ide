# shellcheck shell=bash
# The one way a script installs something into a kind cluster (#2913): deploy/helmfile.yaml.gotmpl. Sourced; the
# caller sets ROOT.

# helmfile_sync <environment> <kube context> <release namespace> [helmfile arguments...]: install or upgrade the
# environment's releases. Useful arguments: `-l tier=cluster|fakes|app` (part of them), `--state-values-set
# name=value` (the state values the helmfile lists), `--set name=value` and `--values file` (over the chart values).
helmfile_sync() {
  local environment="$1" context="$2" namespace="$3"
  shift 3
  helmfile --no-color -f "$ROOT/deploy/helmfile.yaml.gotmpl" -e "$environment" \
    --state-values-set "context=$context,namespace=$namespace" sync "$@"
}
