#!/usr/bin/env bash
# Test of the rootless package helper (#2597), crates/micold-daemon/src/platform/micold-apt.sh, with stub
# apt-get, dpkg-deb and dpkg-query: no network, nothing installed.
set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
HELPER="$ROOT/crates/micold-daemon/src/platform/micold-apt.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
fails=0

check() { # <what> <command>
  if eval "$2"; then echo "ok: $1"; else echo "FAIL: $1"; fails=$((fails + 1)); fi
}

mkdir -p "$work/stub" "$work/etc/sources.list.d" "$work/home"
cat >"$work/etc/sources.list.d/debian.sources" <<'EOF'
Types: deb
URIs: http://deb.debian.org/debian
Suites: bookworm
Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg
EOF
echo 'deb http://mirror.example/debian bookworm main' >"$work/etc/sources.list"

# apt-get: logs its arguments; `--download-only` puts one .deb per name of $STUB_DEBS in the archives of -c.
cat >"$work/stub/apt-get" <<'EOF'
#!/bin/sh
echo "$*" >>"$STUB_LOG"
conf=
prev=
for a in "$@"; do [ "$prev" = -c ] && conf=$a; prev=$a; done
case " $* " in
  *" update "*) [ -z "${STUB_UPDATE_FAILS:-}" ] || exit 100 ;;
  *" --download-only "*)
    cache=$(sed -n 's/^Dir::Cache "\(.*\)";$/\1/p' "$conf")
    for n in $STUB_DEBS; do : >"$cache/archives/${n}_1.0_amd64.deb"; done ;;
esac
EOF
cat >"$work/stub/dpkg-deb" <<'EOF'
#!/bin/sh
name=$(basename "$2"); name=${name%%_*}
case "$1" in
  -f) if [ "$3" = Version ]; then echo 1.0; else echo "$name"; fi ;;
  -x) mkdir -p "$3/usr/bin" && : >"$3/usr/bin/$name" ;;
esac
EOF
cat >"$work/stub/dpkg-query" <<'EOF'
#!/bin/sh
for last; do :; done
[ "$last" = libc6 ] && { printf installed; exit 0; }
exit 1
EOF
chmod +x "$work/stub/"*

run() { # <args of micold-apt>; output in $work/out, apt-get calls in $work/log
  : >"$work/log"
  env HOME="$work/home" PATH="$work/stub:$PATH" STUB_LOG="$work/log" MICOLD_APT_ETC="$work/etc" \
    STUB_DEBS="${STUB_DEBS:-}" STUB_UPDATE_FAILS="${STUB_UPDATE_FAILS:-}" sh "$HELPER" "$@" >"$work/out" 2>&1
}
prefix="$work/home/.local/apt"
own="$prefix/.micold"

STUB_UPDATE_FAILS=1 STUB_DEBS=tree run install tree
rc=$?
check "a failed index update fails the install" '[ $rc -ne 0 ] && [ ! -e "$prefix/usr/bin/tree" ]'

STUB_DEBS="tree libc6" run install tree
rc=$?
check "install succeeds" '[ $rc -eq 0 ]'
check "a new package is unpacked into the prefix" '[ -e "$prefix/usr/bin/tree" ]'
check "a package the system has is not unpacked" '[ ! -e "$prefix/usr/bin/libc6" ]'
check "and the helper says so" 'grep -q "libc6" "$work/out"'
check "the index is fetched first" 'grep -q " update" "$work/log"'
check "packages are only downloaded, without recommends" 'grep -q -- "--no-install-recommends --download-only install -- tree" "$work/log"'
check "apt is never asked to install on the system" '! grep -qv -- "--download-only" < <(grep " install " "$work/log")'
check "apt state and cache are in the prefix" 'grep -qF "Dir::State \"$own/state\";" "$own/apt.conf" && grep -qF "Dir::Cache \"$own/cache\";" "$own/apt.conf"'
check "debian mirrors are read over https" 'grep -qF "URIs: https://deb.debian.org/debian" "$own/etc/sources.list.d/debian.sources"'
check "signatures are still checked against the system keyring" 'grep -q "^Signed-By: /usr/share/keyrings/" "$own/etc/sources.list.d/debian.sources"'
check "other mirrors are left as they are" 'grep -qF "deb http://mirror.example/debian" "$own/etc/sources.list"'
check "downloaded archives are removed" '[ -z "$(ls "$own/cache/archives/"*.deb 2>/dev/null)" ]'

STUB_DEBS="jq" run install jq
check "a fresh index is not fetched again" '! grep -q " update" "$work/log"'
run list
check "list names what was unpacked, once each" '[ "$(sort "$work/out")" = "$(printf "jq 1.0\ntree 1.0")" ]'
run update
check "update fetches the index" 'grep -q " update" "$work/log"'

STUB_DEBS="" run install tree
rc=$?
check "nothing to download is not an error" '[ $rc -eq 0 ] && grep -q "nothing new" "$work/out"'

for bad in "-oAPT::Get::Download-Only=false" "../x" "a b"; do
  run install "$bad"
  rc=$?
  check "refuses the package name '$bad'" '[ $rc -eq 2 ] && [ ! -s "$work/log" ]'
done
run install
check "install without a package is a usage error" '[ $? -eq 2 ]'
run frobnicate
check "an unknown command is a usage error" '[ $? -eq 2 ]'

[ "$fails" -eq 0 ] || { echo "$fails check(s) failed"; exit 1; }
