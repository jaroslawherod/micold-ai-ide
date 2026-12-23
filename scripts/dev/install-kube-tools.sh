#!/usr/bin/env bash
# Install the Kubernetes tools the chart and kind jobs use, at pinned versions, each download
# checked against its pinned sha256 before anything is installed (#1981, FR-005, FR-009).
#
#   install-kube-tools.sh <tool>...       tools: helm kubeconform kind kubectl websocat, and the cluster
#                                         manifests gateway-api envoy-gateway cloudnative-pg calico
#   install-kube-tools.sh --print-pins    one line per tool: <tool> <version> <sha256> <url>
#
# KUBE_TOOLS_DEST is the install directory (default $HOME/.local/bin); the manifests (#1740 M5,
# R12, R9) go to KUBE_MANIFESTS_DEST (default $HOME/.local/share/micold-kube) as <tool>.yaml, for
# scripts/e2e/e2e-kind-prod.sh and e2e-kind-policy.sh to `kubectl apply`. KUBE_TOOLS_URL_<TOOL>
# (upper case, `-` as `_`) replaces a tool's download URL, for the shell test's local file; the pinned sha256
# still applies, so it cannot install anything but the pinned bytes. Linux amd64 only.
#
# The versions and sha256 values come from the upstream release checksum files:
#   helm        https://get.helm.sh/helm-<version>-linux-amd64.tar.gz.sha256sum
#   kubeconform https://github.com/yannh/kubeconform/releases/download/<version>/CHECKSUMS
#   kind        https://github.com/kubernetes-sigs/kind/releases/download/<version>/kind-linux-amd64.sha256sum
#   kubectl     https://dl.k8s.io/release/<version>/bin/linux/amd64/kubectl.sha256
#   websocat    no checksum file: the sha256 was taken from the release asset at the pinned tag (#1957 T040)
# The manifests have no checksum file: their sha256 was taken from the release asset at the pinned
# tag, and a changed byte stops the install.
# helm and kubeconform download as tarballs; kind and kubectl as the bare binary.

set -euo pipefail

HELM_VERSION=v4.3.2
HELM_SHA256=d1c0278d46beab79582d7e50f5b3dc206944ba8e577cde618513fd07daa53983
KUBECONFORM_VERSION=v0.7.0
KUBECONFORM_SHA256=c31518ddd122663b3f3aa874cfe8178cb0988de944f29c74a0b9260920d115d3
KIND_VERSION=v0.33.0
KIND_SHA256=aee6151561422756b764a4ae28e7f44cda5af5a9eead3cc9985112b1de8d8e0d
KUBECTL_VERSION=v1.37.2
KUBECTL_SHA256=c04487523e7aa7d1493f7808174c899db93d7a9cf57531420cd76b9bd415f8f4
WEBSOCAT_VERSION=v1.14.0
WEBSOCAT_SHA256=33a80fcbf2313e3c6e816ddafec333c1a04cc34464d4ba4970d938275775a12f
# Gateway API's standard channel (TLSRoute v1 included), Envoy Gateway (its install.yaml carries the
# controller and its own CRDs), the CloudNativePG operator and Calico (the policy-enforcing CNI of
# deploy/kind/policy.yaml).
GATEWAY_API_VERSION=v1.7.0
GATEWAY_API_SHA256=4e2602c4cbe1afbc394d86f4ac6522e1a5263b01133bba1e40a6d1a549e753a1
ENVOY_GATEWAY_VERSION=v1.10.1
ENVOY_GATEWAY_SHA256=fee298f4b50aecf1e61a356ca89df7efa12b07e897ed1e1a86f57e9fbe0ffb70
CLOUDNATIVE_PG_VERSION=v1.31.0
CLOUDNATIVE_PG_SHA256=8c21ba315125dc9b32f7c7e91dd25afd417b13865d5d4b1fd924b3387a404520
CALICO_VERSION=v3.33.1
CALICO_SHA256=3368e62807b949438842e31f46c9b6df741731b4c755d0a622dd062b2cb20495

tools=(helm kubeconform kind kubectl websocat)
manifests=(gateway-api envoy-gateway cloudnative-pg calico)

version_of() {
  case "$1" in
    helm) echo "$HELM_VERSION" ;; kubeconform) echo "$KUBECONFORM_VERSION" ;;
    kind) echo "$KIND_VERSION" ;; kubectl) echo "$KUBECTL_VERSION" ;; websocat) echo "$WEBSOCAT_VERSION" ;;
    gateway-api) echo "$GATEWAY_API_VERSION" ;; envoy-gateway) echo "$ENVOY_GATEWAY_VERSION" ;;
    cloudnative-pg) echo "$CLOUDNATIVE_PG_VERSION" ;; calico) echo "$CALICO_VERSION" ;;
  esac
}
sha_of() {
  case "$1" in
    helm) echo "$HELM_SHA256" ;; kubeconform) echo "$KUBECONFORM_SHA256" ;;
    kind) echo "$KIND_SHA256" ;; kubectl) echo "$KUBECTL_SHA256" ;; websocat) echo "$WEBSOCAT_SHA256" ;;
    gateway-api) echo "$GATEWAY_API_SHA256" ;; envoy-gateway) echo "$ENVOY_GATEWAY_SHA256" ;;
    cloudnative-pg) echo "$CLOUDNATIVE_PG_SHA256" ;; calico) echo "$CALICO_SHA256" ;;
  esac
}
url_of() {
  case "$1" in
    helm) echo "https://get.helm.sh/helm-${HELM_VERSION}-linux-amd64.tar.gz" ;;
    kubeconform) echo "https://github.com/yannh/kubeconform/releases/download/${KUBECONFORM_VERSION}/kubeconform-linux-amd64.tar.gz" ;;
    kind) echo "https://github.com/kubernetes-sigs/kind/releases/download/${KIND_VERSION}/kind-linux-amd64" ;;
    kubectl) echo "https://dl.k8s.io/release/${KUBECTL_VERSION}/bin/linux/amd64/kubectl" ;;
    websocat) echo "https://github.com/vi/websocat/releases/download/${WEBSOCAT_VERSION}/websocat.x86_64-unknown-linux-musl" ;;
    gateway-api) echo "https://github.com/kubernetes-sigs/gateway-api/releases/download/${GATEWAY_API_VERSION}/standard-install.yaml" ;;
    envoy-gateway) echo "https://github.com/envoyproxy/gateway/releases/download/${ENVOY_GATEWAY_VERSION}/install.yaml" ;;
    cloudnative-pg) echo "https://github.com/cloudnative-pg/cloudnative-pg/releases/download/${CLOUDNATIVE_PG_VERSION}/cnpg-${CLOUDNATIVE_PG_VERSION#v}.yaml" ;;
    calico) echo "https://raw.githubusercontent.com/projectcalico/calico/${CALICO_VERSION}/manifests/calico.yaml" ;;
  esac
}
# The path of the binary inside the tarball; empty for a tool downloaded as the bare binary.
member_of() { case "$1" in helm) echo linux-amd64/helm ;; kubeconform) echo kubeconform ;; *) echo "" ;; esac; }

is_manifest() { local t; for t in "${manifests[@]}"; do [ "$t" = "$1" ] && return 0; done; return 1; }
known() { local t; for t in "${tools[@]}" "${manifests[@]}"; do [ "$t" = "$1" ] && return 0; done; return 1; }

usage() {
  echo "usage: $0 <tool>... | --print-pins   (tools: ${tools[*]} ${manifests[*]})" >&2
  exit 2
}

[ "$#" -gt 0 ] || usage
if [ "$1" = --print-pins ]; then
  for t in "${tools[@]}" "${manifests[@]}"; do echo "$t $(version_of "$t") $(sha_of "$t") $(url_of "$t")"; done
  exit 0
fi
for t in "$@"; do known "$t" || { echo "install-kube-tools: unknown tool '$t' (known: ${tools[*]} ${manifests[*]})" >&2; exit 2; }; done

if [ "$(uname -s)-$(uname -m)" != Linux-x86_64 ]; then
  echo "install-kube-tools: only Linux amd64 is pinned, this is $(uname -s)-$(uname -m)" >&2
  exit 1
fi

dest="${KUBE_TOOLS_DEST:-$HOME/.local/bin}"
manifest_dest="${KUBE_MANIFESTS_DEST:-$HOME/.local/share/micold-kube}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

for t in "$@"; do
  override="KUBE_TOOLS_URL_$(tr '[:lower:]-' '[:upper:]_' <<<"$t")"
  url="${!override:-$(url_of "$t")}"
  want="$(sha_of "$t")"
  echo "install-kube-tools: $t $(version_of "$t") from $url"
  if ! curl -sSLfo "$work/$t.tar.gz" "$url"; then
    echo "install-kube-tools: $t: download failed: $url" >&2
    exit 1
  fi
  got="$(sha256sum "$work/$t.tar.gz" | cut -d' ' -f1)"
  if [ "$got" != "$want" ]; then
    echo "install-kube-tools: $t: sha256 mismatch: want $want, got $got; nothing installed" >&2
    exit 1
  fi
  if is_manifest "$t"; then
    mkdir -p "$manifest_dest"
    install -m 0644 "$work/$t.tar.gz" "$manifest_dest/$t.yaml"
    echo "install-kube-tools: $t installed in $manifest_dest"
    continue
  fi
  member="$(member_of "$t")"
  if [ -n "$member" ]; then
    tar -xzf "$work/$t.tar.gz" -C "$work" "$member"
  else
    member="$t.tar.gz" # the download is the binary itself
  fi
  mkdir -p "$dest"
  install -m 0755 "$work/$member" "$dest/$t"
  echo "install-kube-tools: $t installed in $dest"
done
