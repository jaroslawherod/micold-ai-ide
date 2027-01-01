#!/usr/bin/env bash
# Drives scripts/engine-proof/engine-proof.sh (#3479) offline: the rendered pod, and the exit status
# against a stand-in kubectl that fails one chosen step.

set -uo pipefail

cd "$(git rev-parse --show-toplevel)" || exit 1
SCRIPT="$PWD/scripts/engine-proof/engine-proof.sh"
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

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

full="$("$SCRIPT" --render)"
has() { grep -qF -- "$2" <<<"$1"; }
lacks() { ! grep -qF -- "$2" <<<"$1"; }
check "the pod has its own user namespace" has "$full" "hostUsers: false"
check "no container is privileged" lacks "$full" "privileged:"
check "no volume comes from the node" lacks "$full" "hostPath"
check "the agent container keeps the worker's security context" has "$full" "securityContext: *restricted"

# Every removal the script offers changes the pod, and stays unprivileged. kind-config and inner-sys
# change only what happens inside it.
settings="$(sed -n 's/^SETTINGS="\(.*\)"$/\1/p' "$SCRIPT")"
check "the script lists its settings" test -n "$settings"
for s in $settings; do
  out="$("$SCRIPT" --without "$s" --render)"
  case "$s" in kind-config | inner-sys) continue ;; esac
  if [ "$out" != "$full" ] && lacks "$out" "privileged:" && has "$out" "hostUsers: false"; then
    pass "--without $s changes the pod"
  else
    fail "--without $s changes the pod"
  fi
done
check "--without writable-cgroups drops the RuntimeClass" lacks "$("$SCRIPT" --without writable-cgroups --render)" "runtimeClassName"
check "--caps replaces the capabilities" has "$("$SCRIPT" --caps SYS_ADMIN,NET_ADMIN --render)" "add: [SYS_ADMIN, NET_ADMIN]"
"$SCRIPT" --without nonsense --render >/dev/null 2>&1
check "an unknown setting is a usage error" test $? = 2

# The inner runtime wrapper rewrites the sysfs mount of the bundle it is given, and only that one.
mkdir "$work/bundle"
echo '{"mounts":[{"destination":"/proc","type":"proc","source":"proc"},{"destination":"/sys","type":"sysfs","source":"sysfs","options":["nosuid","noexec","nodev"]}]}' >"$work/bundle/config.json"
sed 's#^exec /usr/local/sbin/runc#exec echo#' scripts/engine-proof/runc-sys.sh >"$work/runc-sys"
check "the wrapper passes the arguments on" test "$(sh "$work/runc-sys" create --bundle "$work/bundle" id)" = "create --bundle $work/bundle id"
check "the wrapper binds /sys in place of a new sysfs" grep -qF '"type":"bind","source":"/sys","options":["rbind","nosuid"' "$work/bundle/config.json"
check "the wrapper leaves other mounts" grep -qF '"type":"proc","source":"proc"' "$work/bundle/config.json"

mkdir "$work/bin"
cat >"$work/bin/kubectl" <<'STANDIN'
#!/usr/bin/env bash
# Answers the script's calls; $FAIL names a fragment of the one call that fails.
args="$*"
[ -n "${FAIL:-}" ] && [[ "$args" == *"$FAIL"* ]] && exit 1
case "$args" in
  *"apply -f -"*) cat >/dev/null ;;
  *uid_map*) echo "${UID_MAP:-0 131072 65536}" ;;
  *"awk "*) echo 60000000 ;;
  *"cat /sys/fs/cgroup/memory"*) echo 1048576 ;;
esac
exit 0
STANDIN
printf '#!/usr/bin/env bash\nexit 0\n' >"$work/bin/sleep"
chmod +x "$work/bin/"*

status() { # runs the script against the stand-in, prints its exit status
  env PATH="$work/bin:$PATH" "$@" "$SCRIPT" >"$work/out" 2>&1
  echo $?
}
expect() { # <name> <status> <env...>
  local name="$1" want="$2" got
  shift 2
  got="$(status "$@")"
  if [ "$got" = "$want" ]; then pass "$name"; else fail "$name" "exit $got, not $want: $(tail -n 5 "$work/out")"; fi
}
expect "a cluster that runs exits 0" 0 FAIL=
expect "a pod that never gets Ready fails" 1 "FAIL=wait --for=condition=Ready pod/engine-proof"
expect "a failed kind create fails" 1 "FAIL=kind create cluster"
expect "a node whose containerd cannot be told to bind /sys fails" 1 "FAIL=config.toml"
expect "a node that is not Ready fails" 1 "FAIL=wait --for=condition=Ready node"
expect "no running pod in the inner cluster fails" 1 "FAIL=wait --for=condition=Ready pod/probe"
expect "an inner system pod that is not Ready fails" 1 "FAIL=wait --for=condition=Ready pod --all"
expect "a pod in the node's user namespace fails" 2 "UID_MAP=0 0 4294967295"

[ "$failures" = 0 ] || exit 1
