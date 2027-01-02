#!/usr/bin/env bash
# Drives scripts/dev/install-kube-tools.sh (#1981, FR-005, FR-009) with local file URLs: no network.
#
# A download whose sha256 differs from the pin must abort before anything is installed, and every
# pin must be a full sha256. The real downloads are proven by the `kube-chart` CI job, which runs
# the script against the upstream URLs.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/dev/install-kube-tools.sh"

failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export KUBE_TOOLS_PAUSE=0

# A tarball shaped like helm's, whose bytes cannot match the pin.
mkdir -p "$work/src/linux-amd64" "$work/dest"
printf '#!/bin/sh\necho fake helm\n' >"$work/src/linux-amd64/helm"
chmod +x "$work/src/linux-amd64/helm"
tar -C "$work/src" -czf "$work/helm.tar.gz" linux-amd64

out="$(KUBE_TOOLS_DEST="$work/dest" KUBE_TOOLS_URL_HELM="file://$work/helm.tar.gz" \
  "$SCRIPT" helm 2>&1)"
rc=$?
if [ "$rc" -ne 0 ]; then ok "checksum mismatch exits non-zero"; else fail "checksum mismatch exits non-zero (exit 0)"; fi
if [ ! -e "$work/dest/helm" ]; then ok "nothing installed on a mismatch"; else fail "nothing installed on a mismatch"; fi
if grep -q 'helm' <<<"$out" && grep -qi 'sha256' <<<"$out"; then ok "mismatch message names the tool and sha256"; else fail "mismatch message names the tool and sha256 (got: $out)"; fi

out="$(KUBE_TOOLS_DEST="$work/dest" KUBE_TOOLS_URL_KUBECONFORM="file://$work/missing.tar.gz" \
  "$SCRIPT" kubeconform 2>&1)"
rc=$?
if [ "$rc" -ne 0 ] && [ ! -e "$work/dest/kubeconform" ]; then ok "failed download exits non-zero, installs nothing"; else fail "failed download exits non-zero, installs nothing (exit $rc)"; fi

out="$(KUBE_TOOLS_DEST="$work/dest" "$SCRIPT" nosuchtool 2>&1)"
rc=$?
if [ "$rc" -eq 2 ] && grep -q 'nosuchtool' <<<"$out"; then ok "unknown tool is a usage error naming it"; else fail "unknown tool is a usage error naming it (exit $rc: $out)"; fi

# #3458: a refused download is tried again. The stub curl refuses the first $REFUSALS calls as GitHub's
# 403 does (exit 22 under -f), then delivers the wrong bytes: the pin still stops the install.
mkdir -p "$work/flaky"
cat >"$work/flaky/curl" <<'STUB'
#!/usr/bin/env bash
# curl -sSLfo <file> <url>
echo x >>"$CALLS"
[ "$(wc -l <"$CALLS")" -gt "$REFUSALS" ] || exit 22
echo wrong >"$2"
STUB
chmod +x "$work/flaky/curl"
flaky() { # <refusals>
  : >"$work/calls"
  out="$(PATH="$work/flaky:$PATH" CALLS="$work/calls" REFUSALS="$1" KUBE_TOOLS_DEST="$work/dest" "$SCRIPT" kind 2>&1)"
  rc=$?
  calls="$(wc -l <"$work/calls")"
}
flaky 1
if [ "$calls" -eq 2 ] && ! grep -q 'download failed' <<<"$out"; then ok "a download refused once is tried again and gets through"; else fail "a download refused once is tried again and gets through ($calls calls: $out)"; fi
if [ "$rc" -ne 0 ] && [ ! -e "$work/dest/kind" ] && grep -q 'kind: sha256 mismatch' <<<"$out"; then ok "a wrong file is never installed, nor fetched again"; else fail "a wrong file is never installed, nor fetched again (exit $rc: $out)"; fi
flaky 99
if [ "$rc" -ne 0 ] && [ "$calls" -eq 4 ] && grep -qE 'kind: download failed: https://github\.com/kubernetes-sigs/kind/' <<<"$out"; then ok "a download that keeps failing fails after four tries and names the URL"; else fail "a download that keeps failing fails after four tries and names the URL (exit $rc, $calls calls: $out)"; fi

# kind and kubectl download as the bare binary: a mismatching one installs nothing either.
printf '#!/bin/sh\necho fake kind\n' >"$work/kind"
out="$(KUBE_TOOLS_DEST="$work/dest" KUBE_TOOLS_URL_KIND="file://$work/kind" "$SCRIPT" kind 2>&1)"
rc=$?
if [ "$rc" -ne 0 ] && [ ! -e "$work/dest/kind" ] && grep -q 'kind' <<<"$out"; then ok "bare-binary mismatch exits non-zero, installs nothing"; else fail "bare-binary mismatch exits non-zero, installs nothing (exit $rc: $out)"; fi

# The cluster manifests (#1740 M5) install under KUBE_MANIFESTS_DEST, never in the bin directory, and a
# mismatch installs nothing there either.
printf 'kind: Fake\n' >"$work/gw.yaml"
out="$(KUBE_TOOLS_DEST="$work/dest" KUBE_MANIFESTS_DEST="$work/man" KUBE_TOOLS_URL_GATEWAY_API="file://$work/gw.yaml" \
  "$SCRIPT" gateway-api 2>&1)"
rc=$?
if [ "$rc" -ne 0 ] && [ ! -e "$work/man/gateway-api.yaml" ] && grep -qi 'sha256' <<<"$out"; then ok "manifest mismatch exits non-zero, installs nothing"; else fail "manifest mismatch exits non-zero, installs nothing (exit $rc: $out)"; fi

# The charts (#2913): a registry one is pulled with helm, checked the same way, and named with its version.
mkdir -p "$work/bin"
cat >"$work/bin/helm" <<'STUB'
#!/bin/sh
# helm pull <url> --version <v> -d <dir>
[ -d "$6" ] || exit 1
echo fake >"$6/${2##*/}-$4.tgz"
STUB
chmod +x "$work/bin/helm"
out="$(PATH="$work/bin:$PATH" KUBE_TOOLS_DEST="$work/dest" KUBE_MANIFESTS_DEST="$work/man" "$SCRIPT" gateway-helm 2>&1)"
rc=$?
if [ "$rc" -ne 0 ] && [ -z "$(ls -A "$work/man" 2>/dev/null)" ] && grep -q 'gateway-helm: sha256 mismatch' <<<"$out"; then ok "a registry chart's mismatch exits non-zero, installs nothing"; else fail "a registry chart's mismatch exits non-zero, installs nothing (exit $rc: $out)"; fi
out="$(KUBE_MANIFESTS_DEST=/m "$SCRIPT" --path cloudnative-pg 2>&1)"
if [[ "$out" =~ ^/m/cloudnative-pg-[0-9]+\.[0-9]+\.[0-9]+\.tgz$ ]]; then ok "--path names the chart's file with its version"; else fail "--path names the chart's file with its version (got: $out)"; fi
"$SCRIPT" --path helm >/dev/null 2>&1
if [ "$?" -eq 2 ]; then ok "--path of a tool that is no chart is a usage error"; else fail "--path of a tool that is no chart is a usage error"; fi

out="$("$SCRIPT" --print-pins 2>&1)"
rc=$?
for tool in helm helmfile kubeconform kind kubectl gateway-api gateway-helm gateway-crds-helm cloudnative-pg tigera-operator calico-crds cloudnative-pg-manifest; do
  line="$(grep "^$tool " <<<"$out")"
  if [ "$rc" -eq 0 ] && grep -qE "^$tool v?[0-9]+\.[0-9]+\.[0-9]+ [0-9a-f]{64} (https|oci)://" <<<"$line"; then
    ok "$tool has a version, a full sha256 and a URL"
  else
    fail "$tool has a version, a full sha256 and a URL (got: '$line')"
  fi
done

echo
if [ "$failures" -ne 0 ]; then
  echo "install-kube-tools: $failures of $cases case(s) failed"
  exit 1
fi
echo "install-kube-tools: all $cases cases passed"
