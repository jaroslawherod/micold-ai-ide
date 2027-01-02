#!/usr/bin/env bash
# Drives scripts/engine-proof/engine-proof.sh (#3479) offline: the rendered pods, the inner runtime
# wrapper, and the exit status against a stand-in kubectl that fails one chosen step.

set -uo pipefail

cd "$(git rev-parse --show-toplevel)" || exit 1
dir="$PWD/scripts/engine-proof"
SCRIPT="$dir/engine-proof.sh"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() {
  printf 'FAIL  %s\n' "$1"
  [ $# -gt 1 ] && printf '      %s\n' "$2"
  failures=$((failures + 1))
}
check() { # <name> <command...>
  local name="$1"
  shift
  if "$@"; then pass "$name"; else fail "$name"; fi
}
has() { grep -qF -- "$2" <<<"$1"; }
lacks() { ! grep -qF -- "$2" <<<"$1"; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

full="$("$SCRIPT" --render)"
check "the pod has its own user namespace" has "$full" "hostUsers: false"
check "the engine runs in the agent's container, which is the only one" test "$(grep -c '^    - name:' <<<"$full")" = 1
check "the agent keeps its user and a read-only root" has "$full" "runAsUser: 65532"
check "the root filesystem is read-only" has "$full" "readOnlyRootFilesystem: true"
check "the only capabilities are those of newuidmap" has "$full" "add: [SETUID, SETGID]"

for p in "$dir"/profiles/*.sh; do
  p="$(basename "$p" .sh)"
  out="$("$SCRIPT" --profile "$p" --render)"
  check "$p: no privileged container" lacks "$out" "privileged:"
  check "$p: no volume comes from the node" lacks "$out" "hostPath"
done
gvisor="$("$SCRIPT" --profile gvisor-podman --render)"
check "gVisor gets no user namespace of the pod" lacks "$gvisor" "hostUsers"
check "gVisor gets no procMount" lacks "$gvisor" "procMount"

# Every removal the script offers changes the pod. sys-bind and inner-sys change only what the
# container is told.
settings="$(sed -n 's/^SETTINGS="\(.*\)"$/\1/p' "$dir/profiles/runc.sh")"
check "the runc profile lists its settings" test -n "$settings"
for s in $settings; do
  if [ "$("$SCRIPT" --without "$s" --render)" != "$full" ]; then pass "--without $s changes the pod"; else fail "--without $s changes the pod"; fi
done
for p in gvisor-podman-hostnet gvisor-docker; do
  base="$("$SCRIPT" --profile "$p" --render)"
  # The settings of gvisor-podman-hostnet are gvisor-podman's.
  from="$p"
  [ "$p" = gvisor-podman-hostnet ] && from=gvisor-podman
  settings="$(sed -n 's/^SETTINGS="\([^"]*\)".*/\1/p' "$dir/profiles/$from.sh")"
  check "the $p profile lists its settings" test -n "$settings"
  for s in $settings; do
    if [ "$("$SCRIPT" --profile "$p" --without "$s" --render)" != "$base" ]; then
      pass "$p --without $s changes the pod"
    else fail "$p --without $s changes the pod"; fi
  done
done
"$SCRIPT" --without nonsense --render >/dev/null 2>&1
check "an unknown setting is a usage error" test $? = 2
"$SCRIPT" --profile nonsense --render >/dev/null 2>&1
check "an unknown profile is a usage error" test $? = 2

# The inner runtime wrapper rewrites the bundle it is given, as containerd writes it.
mkdir "$work/bundle"
echo '{"process":{"user":{"uid":65535,"gid":65535,"additionalGids":[65535]}},"mounts":[{"destination":"/proc","type":"proc","source":"proc"},{"destination":"/sys","type":"sysfs","source":"sysfs","options":["nosuid","noexec","nodev"]}]}' >"$work/bundle/config.json"
sed 's#^exec /usr/local/sbin/runc#exec echo#' "$dir/pod/runc-sys.sh" >"$work/runc-sys"
check "the wrapper passes the arguments on" test "$(sh "$work/runc-sys" create --bundle "$work/bundle" id)" = "create --bundle $work/bundle id"
check "the wrapper binds the read-only /sys in place of a new sysfs" grep -qF '"type":"bind","source":"/sys","options":["rbind","nosuid","noexec","nodev","ro"]' "$work/bundle/config.json"
check "the wrapper gives the pause user an ID that exists" grep -qF '"user":{"uid":65534,"gid":65534}' "$work/bundle/config.json"
check "the wrapper leaves other mounts" grep -qF '"type":"proc","source":"proc"' "$work/bundle/config.json"

mkdir "$work/bin"
cat >"$work/bin/kubectl" <<'STANDIN'
#!/usr/bin/env bash
# Answers the script's calls; $FAIL names a fragment of the one call that fails.
args="$*"
[ -n "${FAIL:-}" ] && [[ "$args" == *"$FAIL"* ]] && exit 1
case "$args" in
  *"apply "*"-f -"*) cat >/dev/null ;;
  *uid_map*) echo "${UID_MAP:-0 131072 65536}" ;;
esac
exit 0
STANDIN
printf '#!/usr/bin/env bash\nexit 0\n' >"$work/bin/sleep"
chmod +x "$work/bin/"*

expect() { # <name> <status> <env...>
  local name="$1" want="$2" got=0
  shift 2
  env PATH="$work/bin:$PATH" "$@" "$SCRIPT" >"$work/out" 2>&1 || got=$?
  if [ "$got" = "$want" ]; then pass "$name"; else fail "$name" "exit $got, not $want: $(tail -n 5 "$work/out")"; fi
}
expect "every goal working exits 0" 0 FAIL=
expect "a pod that never gets Ready fails" 1 "FAIL=wait --for=condition=Ready pod/engine-proof"
expect "an engine that does not answer fails" 1 "FAIL=podman info"
expect "a failed Testcontainers goal fails" 1 "FAIL=goals.sh testcontainers"
expect "a failed build goal fails" 1 "FAIL=goals.sh build"
expect "a cluster that does not come up fails" 1 "FAIL=goals.sh kind"
expect "a pod in the node's user namespace fails" 2 "UID_MAP=0 0 4294967295"

level() { # <name> <status> <env...>
  local name="$1" want="$2" got=0
  shift 2
  env PATH="$work/bin:$PATH" "$@" "$SCRIPT" --pod-security baseline >"$work/out" 2>&1 || got=$?
  if [ "$got" = "$want" ]; then pass "$name"; else fail "$name" "exit $got, not $want: $(tail -n 5 "$work/out")"; fi
}
level "a Pod Security level that admits the pod exits 0" 0 FAIL=
level "a Pod Security level that refuses the pod exits 1" 1 "FAIL=apply --dry-run=server"
level "a namespace that takes no level is a prerequisite" 2 "FAIL=label namespace"

[ "$failures" = 0 ] || exit 1
