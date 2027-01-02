#!/usr/bin/env bash
# Install the Kubernetes tools the chart and kind jobs use, at pinned versions, each download
# checked against its pinned sha256 before anything is installed (#1981, FR-005, FR-009).
#
#   install-kube-tools.sh <tool>...       tools: helm helmfile kubeconform kind kubectl websocat, and what
#                                         deploy/helmfile.yaml.gotmpl installs into a cluster: the charts
#                                         cloudnative-pg gateway-helm gateway-crds-helm tigera-operator
#                                         calico-crds and the manifest gateway-api; cloudnative-pg-manifest
#                                         is the operator as installed before #2913 (e2e row L25)
#   install-kube-tools.sh --print-pins    one line per tool: <tool> <version> <sha256> <url>
#   install-kube-tools.sh --path <chart>  where a chart or manifest is installed
#
# KUBE_TOOLS_DEST is the install directory (default $HOME/.local/bin); charts and manifests (#1740 M5,
# R12, R9) go to KUBE_MANIFESTS_DEST (default $HOME/.local/share/micold-kube), a chart with its version in
# the file name, which the helmfile names too. The gateway charts are only in a registry: helm pulls them, so
# helm comes first in the list or is installed already. KUBE_TOOLS_URL_<TOOL>
# (upper case, `-` as `_`) replaces a tool's download URL, for the shell test's local file; the pinned sha256
# still applies, so it cannot install anything but the pinned bytes. Linux amd64 only.
# A download that fails is tried again (#3458: GitHub answered 403 once): KUBE_TOOLS_TRIES times in all
# (default 4), waiting KUBE_TOOLS_PAUSE seconds (default 5) times the number of the failed try.
#
# The versions and sha256 values come from the upstream release checksum files:
#   helm        https://get.helm.sh/helm-<version>-linux-amd64.tar.gz.sha256sum
#   kubeconform https://github.com/yannh/kubeconform/releases/download/<version>/CHECKSUMS
#   kind        https://github.com/kubernetes-sigs/kind/releases/download/<version>/kind-linux-amd64.sha256sum
#   kubectl     https://dl.k8s.io/release/<version>/bin/linux/amd64/kubectl.sha256
#   websocat    no checksum file: the sha256 was taken from the release asset at the pinned tag (#1957 T040)
#   helmfile    https://github.com/helmfile/helmfile/releases/download/<version>/helmfile_<version>_checksums.txt
# The charts and manifests have no checksum file: their sha256 was taken from the release asset (or the
# registry's chart layer) at the pinned tag, and a changed byte stops the install.
# helm, helmfile and kubeconform download as tarballs; kind and kubectl as the bare binary.

set -euo pipefail

HELM_VERSION=v4.3.2
HELM_SHA256=d1c0278d46beab79582d7e50f5b3dc206944ba8e577cde618513fd07daa53983
HELMFILE_VERSION=v1.9.0
HELMFILE_SHA256=8508bb7791ec5e934810f41f5d4919677819723499153245d182294c103ba563
KUBECONFORM_VERSION=v0.7.0
KUBECONFORM_SHA256=c31518ddd122663b3f3aa874cfe8178cb0988de944f29c74a0b9260920d115d3
KIND_VERSION=v0.33.0
KIND_SHA256=aee6151561422756b764a4ae28e7f44cda5af5a9eead3cc9985112b1de8d8e0d
KUBECTL_VERSION=v1.37.2
KUBECTL_SHA256=c04487523e7aa7d1493f7808174c899db93d7a9cf57531420cd76b9bd415f8f4
WEBSOCAT_VERSION=v1.14.0
WEBSOCAT_SHA256=33a80fcbf2313e3c6e816ddafec333c1a04cc34464d4ba4970d938275775a12f
# Gateway API's standard channel (TLSRoute v1 included), the charts of Envoy Gateway and its own CRDs, the
# CloudNativePG operator (chart 0.30.0 is operator 1.31.0) and Calico's operator and its CRDs (the
# policy-enforcing CNI of deploy/kind/policy.yaml). A new version also changes deploy/helmfile.yaml.gotmpl.
GATEWAY_API_VERSION=v1.7.0
GATEWAY_API_SHA256=4e2602c4cbe1afbc394d86f4ac6522e1a5263b01133bba1e40a6d1a549e753a1
ENVOY_GATEWAY_VERSION=v1.10.1
GATEWAY_HELM_SHA256=dfbd40989c21e3a75434e45c5bbf0ecd4cdf5a05443861eaa4f1d80782cc3148
GATEWAY_CRDS_HELM_SHA256=7de95edc9356afe25345df83dbb70984a5f12c53ce4ce60463ee21dce737181c
CLOUDNATIVE_PG_VERSION=0.30.0
CLOUDNATIVE_PG_SHA256=993da831f6ef8dd38b8d22da88a4c21fc4d5a520c02a1ceee4cde4f593e77c3c
CLOUDNATIVE_PG_MANIFEST_VERSION=v1.31.0
CLOUDNATIVE_PG_MANIFEST_SHA256=8c21ba315125dc9b32f7c7e91dd25afd417b13865d5d4b1fd924b3387a404520
CALICO_VERSION=v3.33.1
TIGERA_OPERATOR_SHA256=cf1f816efc484fbe0a21a54718e92f0375dd8593ae97567a51730ac759f90828
CALICO_CRDS_SHA256=47dc536203e6b68e011bdc46a518bd5c7d8b5fb0a6b97cb84734162d86230db1

tools=(helm helmfile kubeconform kind kubectl websocat)
manifests=(gateway-api gateway-helm gateway-crds-helm cloudnative-pg tigera-operator calico-crds cloudnative-pg-manifest)

version_of() {
  case "$1" in
    helm) echo "$HELM_VERSION" ;; helmfile) echo "$HELMFILE_VERSION" ;; kubeconform) echo "$KUBECONFORM_VERSION" ;;
    kind) echo "$KIND_VERSION" ;; kubectl) echo "$KUBECTL_VERSION" ;; websocat) echo "$WEBSOCAT_VERSION" ;;
    gateway-api) echo "$GATEWAY_API_VERSION" ;; gateway-helm | gateway-crds-helm) echo "$ENVOY_GATEWAY_VERSION" ;;
    cloudnative-pg) echo "$CLOUDNATIVE_PG_VERSION" ;; cloudnative-pg-manifest) echo "$CLOUDNATIVE_PG_MANIFEST_VERSION" ;;
    tigera-operator | calico-crds) echo "$CALICO_VERSION" ;;
  esac
}
sha_of() {
  case "$1" in
    helm) echo "$HELM_SHA256" ;; helmfile) echo "$HELMFILE_SHA256" ;; kubeconform) echo "$KUBECONFORM_SHA256" ;;
    kind) echo "$KIND_SHA256" ;; kubectl) echo "$KUBECTL_SHA256" ;; websocat) echo "$WEBSOCAT_SHA256" ;;
    gateway-api) echo "$GATEWAY_API_SHA256" ;; gateway-helm) echo "$GATEWAY_HELM_SHA256" ;;
    gateway-crds-helm) echo "$GATEWAY_CRDS_HELM_SHA256" ;; cloudnative-pg) echo "$CLOUDNATIVE_PG_SHA256" ;;
    cloudnative-pg-manifest) echo "$CLOUDNATIVE_PG_MANIFEST_SHA256" ;;
    tigera-operator) echo "$TIGERA_OPERATOR_SHA256" ;; calico-crds) echo "$CALICO_CRDS_SHA256" ;;
  esac
}
url_of() {
  case "$1" in
    helm) echo "https://get.helm.sh/helm-${HELM_VERSION}-linux-amd64.tar.gz" ;;
    helmfile) echo "https://github.com/helmfile/helmfile/releases/download/${HELMFILE_VERSION}/helmfile_${HELMFILE_VERSION#v}_linux_amd64.tar.gz" ;;
    kubeconform) echo "https://github.com/yannh/kubeconform/releases/download/${KUBECONFORM_VERSION}/kubeconform-linux-amd64.tar.gz" ;;
    kind) echo "https://github.com/kubernetes-sigs/kind/releases/download/${KIND_VERSION}/kind-linux-amd64" ;;
    kubectl) echo "https://dl.k8s.io/release/${KUBECTL_VERSION}/bin/linux/amd64/kubectl" ;;
    websocat) echo "https://github.com/vi/websocat/releases/download/${WEBSOCAT_VERSION}/websocat.x86_64-unknown-linux-musl" ;;
    gateway-api) echo "https://github.com/kubernetes-sigs/gateway-api/releases/download/${GATEWAY_API_VERSION}/standard-install.yaml" ;;
    gateway-helm | gateway-crds-helm) echo "oci://docker.io/envoyproxy/$1" ;;
    cloudnative-pg) echo "https://github.com/cloudnative-pg/charts/releases/download/cloudnative-pg-v${CLOUDNATIVE_PG_VERSION}/cloudnative-pg-${CLOUDNATIVE_PG_VERSION}.tgz" ;;
    cloudnative-pg-manifest) echo "https://github.com/cloudnative-pg/cloudnative-pg/releases/download/${CLOUDNATIVE_PG_MANIFEST_VERSION}/cnpg-${CLOUDNATIVE_PG_MANIFEST_VERSION#v}.yaml" ;;
    tigera-operator) echo "https://github.com/projectcalico/calico/releases/download/${CALICO_VERSION}/tigera-operator-${CALICO_VERSION}.tgz" ;;
    calico-crds) echo "https://github.com/projectcalico/calico/releases/download/${CALICO_VERSION}/crd.projectcalico.org.v1-${CALICO_VERSION}.tgz" ;;
  esac
}
# The path of the binary inside the tarball; empty for a tool downloaded as the bare binary.
member_of() { case "$1" in helm) echo linux-amd64/helm ;; helmfile) echo helmfile ;; kubeconform) echo kubeconform ;; *) echo "" ;; esac; }

# The file a chart or manifest is installed as.
file_of() {
  case "$1" in
    gateway-api | cloudnative-pg-manifest) echo "$1.yaml" ;;
    calico-crds) echo "crd.projectcalico.org.v1-$(version_of "$1").tgz" ;;
    *) echo "$1-$(version_of "$1").tgz" ;;
  esac
}

is_manifest() { local t; for t in "${manifests[@]}"; do [ "$t" = "$1" ] && return 0; done; return 1; }
known() { local t; for t in "${tools[@]}" "${manifests[@]}"; do [ "$t" = "$1" ] && return 0; done; return 1; }

usage() {
  echo "usage: $0 <tool>... | --print-pins | --path <chart>   (tools: ${tools[*]} ${manifests[*]})" >&2
  exit 2
}

[ "$#" -gt 0 ] || usage
if [ "$1" = --print-pins ]; then
  for t in "${tools[@]}" "${manifests[@]}"; do echo "$t $(version_of "$t") $(sha_of "$t") $(url_of "$t")"; done
  exit 0
fi
manifest_dest="${KUBE_MANIFESTS_DEST:-$HOME/.local/share/micold-kube}"
if [ "$1" = --path ]; then
  [ "$#" = 2 ] && is_manifest "$2" || usage
  echo "$manifest_dest/$(file_of "$2")"
  exit 0
fi
for t in "$@"; do known "$t" || { echo "install-kube-tools: unknown tool '$t' (known: ${tools[*]} ${manifests[*]})" >&2; exit 2; }; done

if [ "$(uname -s)-$(uname -m)" != Linux-x86_64 ]; then
  echo "install-kube-tools: only Linux amd64 is pinned, this is $(uname -s)-$(uname -m)" >&2
  exit 1
fi

dest="${KUBE_TOOLS_DEST:-$HOME/.local/bin}"
tries="${KUBE_TOOLS_TRIES:-4}"
pause="${KUBE_TOOLS_PAUSE:-5}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# fetch <tool> <url> <file>: one try.
fetch() {
  case "$2" in
    oci://*)
      mkdir -p "$work/pull"
      PATH="$dest:$PATH" helm pull "$2" --version "$(version_of "$1")" -d "$work/pull" >/dev/null &&
        mv "$work/pull/${2##*/}-$(version_of "$1").tgz" "$3"
      ;;
    *) curl -sSLfo "$3" "$2" ;;
  esac
}

# download <tool> <url> <file>. Only a failed fetch is tried again, never a checksum mismatch.
# (`curl --retry` does not retry a 403.)
download() {
  local attempt
  for ((attempt = 1; attempt <= tries; attempt++)); do
    fetch "$@" && return 0
    echo "install-kube-tools: $1: attempt $attempt of $tries failed: $2" >&2
    ((attempt < tries)) && sleep "$((pause * attempt))"
  done
  return 1
}

for t in "$@"; do
  override="KUBE_TOOLS_URL_$(tr '[:lower:]-' '[:upper:]_' <<<"$t")"
  url="${!override:-$(url_of "$t")}"
  want="$(sha_of "$t")"
  echo "install-kube-tools: $t $(version_of "$t") from $url"
  if ! download "$t" "$url" "$work/$t.tar.gz"; then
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
    install -m 0644 "$work/$t.tar.gz" "$manifest_dest/$(file_of "$t")"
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
