#!/bin/sh
# Written by micold-daemon; do not edit (#2597).
# Unpacks Debian packages into ~/.local/apt without root: apt downloads them, `dpkg-deb -x` unpacks
# them. No maintainer script runs. specs/2597-rootless-apt/spec.md has the security impact.
set -eu

prefix="${HOME:?}/.local/apt"
own="$prefix/.micold"
etc="${MICOLD_APT_ETC:-/etc/apt}"

usage() {
  cat >&2 <<EOF
usage: micold-apt install PACKAGE...   unpack packages and what they need into $prefix
       micold-apt update               fetch the package index again
       micold-apt list                 what was unpacked
Remove everything with: rm -rf $prefix
EOF
  exit 2
}

# apt with its state, cache and sources in the prefix. `-c` is read after /etc/apt, so it wins.
apt() {
  apt-get -c "$own/apt.conf" "$@"
}

setup() {
  mkdir -p "$own/state/lists/partial" "$own/cache/archives/partial" "$own/etc/sources.list.d" "$own/log"
  # One install at a time: the sessions of a daemon share the volume.
  if command -v flock >/dev/null 2>&1; then
    exec 9>"$own/lock"
    flock 9
  fi
  cat >"$own/apt.conf" <<EOF
Dir::State "$own/state";
Dir::State::status "/var/lib/dpkg/status";
Dir::Cache "$own/cache";
Dir::Log "$own/log";
Dir::Etc::sourcelist "$own/etc/sources.list";
Dir::Etc::sourceparts "$own/etc/sources.list.d";
Debug::NoLocking "1";
#clear APT::Update::Pre-Invoke;
#clear APT::Update::Post-Invoke;
#clear APT::Update::Post-Invoke-Success;
#clear DPkg::Pre-Invoke;
#clear DPkg::Post-Invoke;
EOF
  # The system's sources; the Debian mirrors over https, as a daemon pod may open port 443 only.
  : >"$own/etc/sources.list"
  rm -f "$own/etc/sources.list.d/"*
  for source in "$etc/sources.list" "$etc/sources.list.d/"*.list "$etc/sources.list.d/"*.sources; do
    [ -f "$source" ] || continue
    case "$source" in
      "$etc/sources.list") copy="$own/etc/sources.list" ;;
      *) copy="$own/etc/sources.list.d/${source##*/}" ;;
    esac
    sed -E 's#http://(deb|security)\.debian\.org/#https://\1.debian.org/#g' "$source" >"$copy"
  done
}

update() {
  apt -o APT::Update::Error-Mode=any update
  : >"$own/updated"
}

install_packages() {
  # The index of the last day is good enough.
  [ -n "$(find "$own/updated" -mmin -1440 2>/dev/null)" ] || update
  rm -f "$own/cache/archives/"*.deb
  apt -y --no-install-recommends --download-only install -- "$@"
  found=
  for deb in "$own/cache/archives/"*.deb; do
    [ -f "$deb" ] || continue
    found=1
    name=$(dpkg-deb -f "$deb" Package)
    # A package of the system is never unpacked over: a second libc6 on the library path would break
    # every program of the session.
    if [ "$(dpkg-query -W -f='${db:Status-Status}' "$name" 2>/dev/null || true)" = installed ]; then
      echo "micold-apt: kept the system's $name (a newer one was asked for); if a program does not load, the image has to be rebuilt" >&2
      continue
    fi
    dpkg-deb -x "$deb" "$prefix"
    version=$(dpkg-deb -f "$deb" Version)
    { grep -v "^$name " "$own/installed" 2>/dev/null || true; echo "$name $version"; } >"$own/installed.new"
    mv "$own/installed.new" "$own/installed"
  done
  rm -f "$own/cache/archives/"*.deb
  [ -n "$found" ] || echo "micold-apt: nothing new to unpack"
}

[ $# -gt 0 ] || usage
command=$1
shift
case "$command" in
  install)
    [ $# -gt 0 ] || usage
    # A package name, with an optional :arch and =version; never an option or a path.
    for package in "$@"; do
      case "$package" in
        [!a-z0-9]* | *[!a-zA-Z0-9+.:~=-]*)
          echo "micold-apt: not a package name: $package" >&2
          exit 2
          ;;
      esac
    done
    setup
    install_packages "$@"
    ;;
  update)
    setup
    update
    ;;
  list)
    cat "$own/installed" 2>/dev/null || true
    ;;
  *) usage ;;
esac
