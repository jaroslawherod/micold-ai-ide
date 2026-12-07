#!/bin/sh
# Installs the pinned `mise` release at /usr/local/bin/mise (#1439, #2247). Run by the build of the
# basic image (packaging/basic/Containerfile) and of the orchestrator image's daemon stage
# (Dockerfile.orchestrator), so the two cannot drift: one download, one check.
#
#   install-mise.sh <sha256-file>   <sha256-file> is packaging/basic/mise.sha256 (two `sha256sum`
#                                   lines, linux-x64 and linux-arm64, of one version)
#
# The version is read from the file, not a build `ARG`, so nothing at build time can swap the
# binary without changing the pin. The download is checked against the file in the same script run:
# a mismatch, or no download, fails the build. `TARGETARCH` is empty under the legacy (non-BuildKit)
# builder, so the architecture falls back to the build container's `dpkg --print-architecture`.
# How to update the pin: README.md, "Update mise".
set -eu
sums="$1"
arch_name="${TARGETARCH:-$(dpkg --print-architecture)}"
case "$arch_name" in
  amd64) arch=x64 ;;
  arm64) arch=arm64 ;;
  *) echo "mise: no release for architecture '$arch_name'" >&2; exit 1 ;;
esac
version="$(sed -n 's/^[0-9a-f]\{64\}  mise-v\(.*\)-linux-x64$/\1/p' "$sums")"
test -n "$version"
file="mise-v${version}-linux-${arch}"
cd "$(dirname "$sums")"
curl --retry 5 --retry-all-errors --retry-delay 2 -fsSLo "$file" "https://github.com/jdx/mise/releases/download/v${version}/${file}"
sha256sum -c --ignore-missing "$sums"
test -f "$file"
install -m 0755 "$file" /usr/local/bin/mise
rm -f "$file" "$sums"
