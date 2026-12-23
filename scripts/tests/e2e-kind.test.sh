#!/usr/bin/env bash
# Drives scripts/e2e/e2e-kind.sh (#1981/#1984, FR-008, FR-013, FR-014) with stub docker, kind, kubectl,
# helm and cargo on PATH: no cluster, no network. Each stub appends its arguments to calls.log;
# STUB_HELM_RC, STUB_CARGO_RC and STUB_PODS steer them. The live run is CI's kube-e2e job.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/e2e/e2e-kind.sh"

failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }
check() { if eval "$2"; then ok "$1"; else fail "$1 (exit $rc; out: $out; calls: $(tr '\n' '|' <"$calls" 2>/dev/null))"; fi; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
stubs="$work/bin"
mkdir -p "$stubs"
calls="$work/calls.log"

stub() {
  cat >"$stubs/$1" <<EOF
#!/usr/bin/env bash
echo "$1 \$*" >>"$calls"
$2
EOF
  chmod +x "$stubs/$1"
}
stub docker 'case "$1" in run) exit "${STUB_RUN_RC:-0}" ;; image) [ -z "${STUB_IMAGE_MISSING:-}" ] || exit 1 ;; esac
exit 0'
stub kind 'exit 0'
# The helm stub records the seeded breakage in force (the state file) and fails an install the way
# STUB_HELM_RC says; the cargo stub fails while a breakage is in force with STUB_BREAK_CARGO_RC
# (default 1: the suites catch it), else with STUB_CARGO_RC.
stub helm 'case "$*" in
  uninstall*) : >"'"$work"'/breakage" ;;
  *"testing.breakage="*) sed -E "s/.*testing.breakage=([A-Za-z]+).*/\1/" <<<"$*" >"'"$work"'/breakage" ;;
esac
exit "${STUB_HELM_RC:-0}"'
stub cargo 'echo "MICOLD_E2E=${MICOLD_E2E:-} REQUIRED=${MICOLD_E2E_REQUIRED:-} NS=${MICOLD_E2E_NAMESPACE:-}" >>"'"$calls"'"
echo "DAEMON_IDS=${MICOLD_E2E_DAEMON_IDS:-}" >>"'"$calls"'"
if [ -s "'"$work"'/breakage" ]; then
  b="$(cat "'"$work"'/breakage")"; want=ops; [ "$b" = volume ] && want=restart
  [ -n "${STUB_FAIL_SUITE:-}" ] && want="$STUB_FAIL_SUITE"
  case "$*" in *"--test $want "*) exit "${STUB_BREAK_CARGO_RC:-1}" ;; esac
  exit 0
fi
exit "${STUB_CARGO_RC:-0}"'
# `apply -f -` reads its manifest: a stub that leaves the pipe unread lets `sed | kubectl` die of
# SIGPIPE (141) when sed is slow to finish (#2418).
stub kubectl 'case "$*" in *"get pods"*"-o json"*) echo "{\"items\": [{\"spec\": {\"containers\": [{}], \"volumes\": [{\"name\": \"data\"}]}}]}" ;; *"get pods"*) printf "%s\n" "${STUB_PODS:-micold-0 1/1 Running}" ;; *) echo "kubectl-out $*"; case "$*" in *"apply -f -"*) cat >/dev/null ;; esac ;; esac'
stub uname 'case "$1" in -s) echo "${STUB_OS:-Linux}" ;; -m) echo "${STUB_ARCH:-x86_64}" ;; esac'

# run [env...]: runs the harness with only the stubs and the system basics on PATH.
run() {
  : >"$calls"
  : >"$work/breakage"
  out="$(env PATH="$stubs:/usr/bin:/bin" MICOLD_NO_BUILD_LOCK=1 MICOLD_E2E_DAEMON_IDS=a,b,c MICOLD_E2E_LOG_DIR="$work/logs" "$@" "$SCRIPT" 2>&1)"
  rc=$?
}

# A missing tool is named before any cluster work.
rm "$stubs/kind"
run
check "missing tool exits 1 naming it" '[ "$rc" -eq 1 ] && grep -q "kind" <<<"$out"'
# Exactly nothing beside the runtime probe (docker --version) and the platform probe (uname).
only_probes() { [ -z "$(grep -vxE 'docker --version|uname -[sm]' "$1")" ]; }
check "missing tool: no cluster work" 'only_probes "$calls"'
printf 'docker --version\nkubectl get pods\n' >"$work/probe-check"
check "only_probes rejects a kubectl call" '! only_probes "$work/probe-check"'
stub kind 'exit 0'

run STUB_OS=Darwin STUB_ARCH=arm64
check "not Linux amd64 exits 0 with a skip line" '[ "$rc" -eq 0 ] && grep -qi "skip" <<<"$out"'
check "skip: no cluster work" '! grep -q "^kind\|^helm\|^docker" "$calls"'

run
check "a passing run exits 0" '[ "$rc" -eq 0 ]'
check "cluster deleted before create (default name)" \
  '[ "$(grep -n "^kind delete cluster --name micold-e2e" "$calls" | head -1 | cut -d: -f1)" -lt "$(grep -n "^kind create cluster --name micold-e2e" "$calls" | cut -d: -f1)" ]'
check "image built and loaded" 'grep -q "^docker build -f .*packaging/orchestrator/Dockerfile" "$calls" && grep -q "^docker save -o .* ghcr.io/.*micold-orchestrator:e2e" "$calls" && grep -q "^kind load image-archive --name micold-e2e " "$calls"'
check "chart installed with ci/e2e.yaml and --wait" 'grep -q "^helm upgrade --install micold .*deploy/helm/micold .*-f .*ci/e2e.yaml.*--wait" "$calls"'
check "suites run with MICOLD_E2E=1 and REQUIRED=1" 'grep -q "^cargo test -p micold-e2e --test ops" "$calls" && grep -q "MICOLD_E2E=1 REQUIRED=1 NS=micold-e2e" "$calls"'

# line_of <pattern>: the number of the first line of calls.log matching it.
line_of() { grep -n -- "$1" "$calls" | head -1 | cut -d: -f1; }

check "each suite runs on its own cargo test, restart before link" \
  '[ "$(line_of "^cargo test -p micold-e2e --test ops ")" -lt "$(line_of "^cargo test -p micold-e2e --test restart ")" ] && [ "$(line_of "^cargo test -p micold-e2e --test restart ")" -lt "$(line_of "^cargo test -p micold-e2e --test link ")" ]'
check "refusal runs after the other suites, after a reinstall with ci/corrupt-registry.yaml" \
  '[ "$(line_of "^cargo test -p micold-e2e --test link ")" -lt "$(line_of "^helm upgrade .*ci/corrupt-registry.yaml")" ] && [ "$(line_of "^helm upgrade .*ci/corrupt-registry.yaml")" -lt "$(line_of "^cargo test -p micold-e2e --test refusal")" ]'
check "the corrupt-registry install does not wait for Ready" '! grep "^helm upgrade .*ci/corrupt-registry.yaml" "$calls" | grep -q -- "--wait"'
check "the matrix installs each of the five breakages" \
  '[ "$(grep -c "^helm upgrade .*--set testing.breakage=" "$calls")" -eq 5 ] && for b in command user volume dataDir opsPort; do grep -q "^helm upgrade .*--set testing.breakage=$b " "$calls" || exit 1; done'
check "tokens (#2126) runs after link and before refusal, after an upgrade with ci/tokens.yaml" \
  '[ "$(line_of "^cargo test -p micold-e2e --test link ")" -lt "$(line_of "^helm upgrade .*ci/tokens.yaml")" ] && [ "$(line_of "^helm upgrade .*ci/tokens.yaml")" -lt "$(line_of "^cargo test -p micold-e2e --test tokens")" ] && [ "$(line_of "^cargo test -p micold-e2e --test tokens")" -lt "$(line_of "^helm upgrade .*ci/corrupt-registry.yaml")" ]'
check "the tokens release has the listener and its daemons run in the sessions namespace (#2838)" \
  'grep "^helm upgrade .*ci/tokens.yaml" "$calls" | grep -q "ci/listener.yaml.*provisioner.namespace=micold-e2e-sessions.*daemonTemplates.default.image=micold-daemon:e2e" && grep -q "^kubectl .*create service externalname fake-github" "$calls" && grep -q "^DAEMON_IDS=a,b,c" "$calls"'
check "the tokens install waits for Ready" 'grep "^helm upgrade .*ci/tokens.yaml" "$calls" | grep -q -- "--wait"'
check "the daemon and fake GitHub images are built, smoke-tested (gh among them) and loaded for tokens" \
  'grep -q "^docker build -f .*packaging/orchestrator/Dockerfile --target daemon -t micold-daemon:e2e" "$calls" && grep -q "^docker build -f .*packaging/orchestrator/Dockerfile --target fake-github -t micold-fake-github:e2e" "$calls" && grep -q "^docker run --rm --entrypoint gh micold-daemon:e2e --version" "$calls" && [ "$(grep -c "^kind load image-archive" "$calls")" -eq 4 ]'
check "the fake identity provider image is built for the auth suite's sign-in release (#1733 M2)" \
  'grep -q "^docker build -f .*packaging/orchestrator/Dockerfile --target fake-idp -t micold-fake-idp:e2e" "$calls" && grep -q "MICOLD_E2E_SIGNIN_NAMESPACE=\"\$ns-signin\"" "$ROOT/scripts/e2e/e2e-kind.sh"'
check "the bind-rule release of the auth suite (#1733 M4) is wired" \
  'grep -q "MICOLD_E2E_BINDRULE_NAMESPACE=\"\$ns-bindrule\"" "$ROOT/scripts/e2e/e2e-kind.sh" && [ -x "$ROOT/scripts/e2e/e2e-bindrule-release.sh" ]'
check "the fake GitHub manifest is applied with the e2e image" 'grep -q "^kubectl .*apply -f -" "$calls" && grep -q "^kubectl .*wait pod/fake-github --for=condition=Ready" "$calls"'
check "the matrix runs after refusal" '[ "$(line_of "^cargo test -p micold-e2e --test refusal")" -lt "$(line_of "^helm upgrade .*--set testing.breakage=")" ]'
check "the PVC is deleted before every breakage" \
  'awk "/^helm uninstall micold/ {u = 1} u && /^kubectl .*delete pvc --all/ {u = 0; clean = 1} /^helm upgrade/ {if (/testing.breakage=/) {n++; if (!clean) bad = 1} clean = 0} END {exit !(n == 5 && !bad)}" "$calls"'
# #2852: one job runs what ran on a cluster each: the tokens release and the refusal start from no release and no claim.
check "the tokens release and the refusal are installed on nothing the suites before them left" \
  'awk "/^kubectl .*delete pvc --all/ {clean = 1} /^helm upgrade/ {if (/ci.tokens.yaml|ci.corrupt-registry.yaml/) {n++; if (!clean) bad = 1} clean = 0} END {exit !(n == 2 && !bad)}" "$calls" && [ "$(line_of "delete namespace micold-e2e-fresh micold-e2e-signin micold-e2e-bindrule")" -lt "$(line_of "ci/tokens.yaml")" ]'
check "a breakage whose pod has to come up gets the whole wait, the others half" \
  '[ "$(grep -cE "testing.breakage=(user|volume) .*--timeout 60s" "$calls")" -eq 2 ] && [ "$(grep -cE "testing.breakage=(command|dataDir|opsPort) .*--timeout 30s" "$calls")" -eq 3 ]'
check "a breakage the suites catch passes the run" '[ "$rc" -eq 0 ] && grep -q "breakage opsPort: caught by suite ops" <<<"$out"'
check "cluster deleted at exit" '[ "$(grep -c "^kind delete cluster --name micold-e2e" "$calls")" -ge 2 ]'

run MICOLD_E2E_CLUSTER=other-e2e
check "a distinct MICOLD_E2E_CLUSTER is honoured" 'grep -q "^kind create cluster --name other-e2e" "$calls" && ! grep -q -- "--name micold-e2e" "$calls"'

run MICOLD_E2E_KEEP=1
check "MICOLD_E2E_KEEP=1 keeps the cluster" '[ "$rc" -eq 0 ] && [ "$(grep -c "^kind delete cluster" "$calls")" -eq 1 ] && grep -qi "kept" <<<"$out"'

rm -rf "$work/logs"
run STUB_CARGO_RC=3
check "exit status is the first failing suite's" '[ "$rc" -eq 3 ]'
check "collect_logs writes into the log dir on failure" '[ -s "$work/logs/pods.txt" ] && [ -s "$work/logs/describe.txt" ]'
check "cluster deleted after a failing suite" '[ "$(grep -c "^kind delete cluster" "$calls")" -ge 2 ]'

rm -rf "$work/logs"
run
check "no logs on success" '[ ! -e "$work/logs" ]'

run STUB_HELM_RC=1 STUB_PODS="micold-0 0/1 ImagePullBackOff"
check "a failed install exits non-zero" '[ "$rc" -ne 0 ]'
check "ImagePullBackOff diagnostics name the image" 'grep -q "ImagePullBackOff" <<<"$out" && grep -q "micold-orchestrator:e2e" <<<"$out"'
check "a failed install runs no suite" '! grep -q "^cargo test" "$calls"'

run MICOLD_E2E_SUITES=link,ops
check "MICOLD_E2E_SUITES selects the suites, run in the harness's order" \
  '[ "$(grep -c "^cargo test" "$calls")" -eq 2 ] && [ "$(line_of "^cargo test -p micold-e2e --test ops ")" -lt "$(line_of "^cargo test -p micold-e2e --test link ")" ]'
check "a chosen selection runs neither refusal nor the matrix" '! grep -q "corrupt-registry\|testing.breakage\|--test refusal" "$calls"'

run MICOLD_E2E_SUITES=refusal
check "selecting refusal reinstalls with the corrupt registry and runs only it" \
  '[ "$rc" -eq 0 ] && grep -q "^helm upgrade .*ci/corrupt-registry.yaml" "$calls" && [ "$(grep -c "^cargo test" "$calls")" -eq 1 ] && grep -q "^cargo test -p micold-e2e --test refusal" "$calls"'

run MICOLD_E2E_SUITES=ops MICOLD_E2E_MATRIX=1
check "MICOLD_E2E_MATRIX=1 runs the matrix for a chosen selection" '[ "$(grep -c "testing.breakage=" "$calls")" -eq 5 ]'

run MICOLD_E2E_MATRIX=0
check "MICOLD_E2E_MATRIX=0 skips the matrix" '[ "$rc" -eq 0 ] && ! grep -q "testing.breakage" "$calls"'

run STUB_BREAK_CARGO_RC=0
run STUB_FAIL_SUITE=link
check "a breakage caught by the wrong suite fails the run" '[ "$rc" -ne 0 ] && grep -q "NOT caught by its suite: link failed first, expected ops" <<<"$out"'

run
check "the matrix names the suite that caught each breakage" 'grep -q "breakage volume: caught by suite restart" <<<"$out" && grep -q "breakage command: caught by suite ops" <<<"$out"'

run STUB_BREAK_CARGO_RC=0
check "a seeded breakage no suite catches fails the run, naming it" \
  '[ "$rc" -ne 0 ] && grep -q "breakage command: NOT caught" <<<"$out" && grep -q "breakage opsPort: NOT caught" <<<"$out"'

run MICOLD_E2E_SUITES=network
check "a placeholder suite is listed as skipped naming its issue and runs no cargo test" \
  '[ "$rc" -eq 0 ] && grep -q "suite network: skipped, blocked on #1732" <<<"$out" && ! grep -q "^cargo test" "$calls"'
run MICOLD_E2E_SUITES=ui
check "the ui placeholder names #1954" '[ "$rc" -eq 0 ] && grep -q "suite ui: skipped, blocked on #1954" <<<"$out"'
run MICOLD_E2E_SUITES=ops,ui
check "selecting a suite runs only it; a placeholder beside it is skipped" \
  '[ "$(grep -c "^cargo test" "$calls")" -eq 1 ] && grep -q "^cargo test -p micold-e2e --test ops " "$calls" && grep -q "suite ui: skipped" <<<"$out"'

check "every suite the harness lists is a cargo test target with a main.rs" \
  'for s in $(sed -n "s/^KNOWN_SUITES=\"\(.*\)\"/\1/p" "$SCRIPT"); do [ -f "$ROOT/crates/micold-e2e/tests/$s/main.rs" ] && grep -q "path = \"tests/$s/main.rs\"" "$ROOT/crates/micold-e2e/Cargo.toml" || { echo "no target for $s"; exit 1; }; done'

run MICOLD_E2E_SUITES=nosuch
check "an unknown suite is refused before cluster work" '[ "$rc" -eq 2 ] && grep -q nosuch <<<"$out" && ! grep -q "^kind create" "$calls"'

run MICOLD_E2E_SUITES=ops
check "without tokens selected no extra image is built and ci/tokens.yaml is not installed" '! grep -q "ci/tokens.yaml\|--target daemon\|--target fake-github\|^docker run" "$calls"'

run MICOLD_E2E_SUITES=ops
check "the provisioner block is skipped visibly without MICOLD_E2E_PROVISIONER (#1957 T040)" \
  'grep -q "provisioner e2e skipped (MICOLD_E2E_PROVISIONER not set)" <<<"$out" && ! grep -q "ci/provisioner.yaml" "$calls"'
check "the provisioner mode makes the CA and link Secrets ci/provisioner.yaml names (static)" \
  'grep -q "make_ca_and_link_secrets \"\$provwork\"" "$SCRIPT" && grep -q "secret: micold-ca" "$ROOT/deploy/helm/micold/ci/provisioner.yaml" && grep -q "secret: micold-link-tls" "$ROOT/deploy/helm/micold/ci/provisioner.yaml"'
check "the provisioner mode installs ci/provisioner.yaml and builds the daemon image (static)" \
  'grep -q "ci/provisioner.yaml" "$SCRIPT" && grep -q "want_prov\" = 1" "$SCRIPT"'

# #2473: CI's `e2e-images` job builds every image once; the shards load them and set MICOLD_E2E_PREBUILT=1.
# #2845: the suites come prebuilt too; stand-ins for their test binaries.
mkdir -p "$work/tests"
for s in ops auth tokens; do printf '#!/usr/bin/env bash\necho "prebuilt %s $*" >>"%s"\n' "$s" "$calls" >"$work/tests/$s"; chmod +x "$work/tests/$s"; done
export MICOLD_E2E_TESTS_DIR="$work/tests"
run MICOLD_E2E_PREBUILT=1 MICOLD_E2E_SUITES=ops,auth,tokens
check "MICOLD_E2E_PREBUILT=1 (#2473): no image is built, each prebuilt image is tagged as the one the chart names and every one is loaded" \
  '[ "$rc" -eq 0 ] && ! grep -q "^docker build" "$calls" \
    && grep -q "^docker tag micold-prebuilt/orchestrator-auth-test-control:ci ghcr.io/jaroslawherod/micold-orchestrator:e2e" "$calls" \
    && grep -q "^docker tag micold-prebuilt/daemon:ci micold-daemon:e2e" "$calls" \
    && grep -q "^docker tag micold-prebuilt/fake-github:ci micold-fake-github:e2e" "$calls" \
    && grep -q "^docker tag micold-prebuilt/fake-idp:ci micold-fake-idp:e2e" "$calls" \
    && [ "$(grep -c "^kind load image-archive" "$calls")" -eq 4 ]'
run MICOLD_E2E_PREBUILT=1 MICOLD_E2E_SUITES=ops
check "MICOLD_E2E_PREBUILT=1 runs the prebuilt suite and no cargo (#2845)" 'grep -qx "prebuilt ops --test-threads=1" "$calls" && ! grep -q "^cargo" "$calls"'
check "MICOLD_E2E_PREBUILT=1 tags only the image the selection needs" '[ "$rc" -eq 0 ] && [ "$(grep -c "^docker tag" "$calls")" -eq 1 ]'
run MICOLD_E2E_PREBUILT=1 MICOLD_E2E_SUITES=ops STUB_IMAGE_MISSING=1
check "MICOLD_E2E_PREBUILT=1 with the image not loaded fails before any install, naming the image" \
  '[ "$rc" -ne 0 ] && grep -q "micold-prebuilt/orchestrator-auth-test-control:ci" <<<"$out" && ! grep -q "^docker build\|^helm upgrade" "$calls"'
run MICOLD_E2E_SUITES=ops
check "the switch unset keeps the local run unchanged: the image is built and nothing is tagged" 'grep -q "^docker build" "$calls" && ! grep -q "^docker tag" "$calls"'

# #2850: a shard's set picks the tests scripts/ci/ci-kind-checks.txt declares; no set runs the whole suite.
pr_auth="$(awk -F'|' '$1 == "pr" && $2 == "auth" { printf " %s", $3 }' "$ROOT/scripts/ci/ci-kind-checks.txt")"
run MICOLD_E2E_PREBUILT=1 MICOLD_E2E_SUITES=auth MICOLD_E2E_SET=pr
check "MICOLD_E2E_SET=pr runs only the tests declared for pull requests" '[ "$rc" -eq 0 ] && [ -n "$pr_auth" ] && grep -qx "prebuilt auth --test-threads=1$pr_auth" "$calls"'
run MICOLD_E2E_PREBUILT=1 MICOLD_E2E_SUITES=auth MICOLD_E2E_SET=full
check "MICOLD_E2E_SET=full skips exactly those" '[ "$rc" -eq 0 ] && grep -qx "prebuilt auth --test-threads=1${pr_auth// / --skip }" "$calls"'
run MICOLD_E2E_PREBUILT=1 MICOLD_E2E_SUITES=auth
check "no MICOLD_E2E_SET runs the whole suite" '[ "$rc" -eq 0 ] && grep -qx "prebuilt auth --test-threads=1" "$calls"'
run MICOLD_E2E_PREBUILT=1 MICOLD_E2E_SUITES=auth MICOLD_E2E_SET=some
check "an unknown MICOLD_E2E_SET fails and runs no suite" '[ "$rc" -ne 0 ] && grep -q "expected pr, full or unset" <<<"$out" && ! grep -q "^prebuilt auth" "$calls"'

# #2852: a script step declared for the full set is left out on a pull request alone. A step nobody declared so always runs.
steps() { MICOLD_E2E_SET="$1" KIND_CHECKS="$work/checks" bash -c '. "$0/scripts/lib/kind-checks.sh"; set -euo pipefail; for s in A1 A10 A2; do if kind_step x.sh "$s"; then echo "$s"; fi; done | paste -sd" "' "$ROOT"; }
printf 'pr|x.sh|A1\nfull|x.sh|A10|t|f|m\nfull|y.sh|A2|t|f|m\n' >"$work/checks"
check "MICOLD_E2E_SET=pr leaves out a step declared for the full set, and only that one" '[ "$(steps pr)" = "A1 A2" ]'
check "every step runs in the full set and in a local run" '[ "$(steps full)" = "A1 A10 A2" ] && [ "$(steps "")" = "A1 A10 A2" ]'

run MICOLD_E2E_SUITES=tokens,restart MICOLD_E2E_ARGS_tokens="--skip stateless::"
check "a suite's extra libtest arguments (MICOLD_E2E_ARGS_<suite>, #2473) reach its cargo test and no other" \
  'grep -q "^cargo test -p micold-e2e --test tokens -- --test-threads=1 --skip stateless::" "$calls" && ! grep "^cargo test -p micold-e2e --test restart" "$calls" | grep -q "stateless"'

run STUB_RUN_RC=1 MICOLD_E2E_SUITES=tokens
check "an image that fails the smoke test fails the run before any install" '[ "$rc" -ne 0 ] && grep -q "MISSING: git" <<<"$out" && ! grep -q "^helm upgrade" "$calls"'

# #2838: the tokens release's daemons, added through stubbed client calls.
tok_log="$work/tok.log"
tok_out="$(
  ns=micold-e2e tok_ns=micold-e2e-sessions
  say() { echo "$*"; }
  sleep() { :; }
  e2e_owner_signin() { :; }
  e2e_add_start() { echo "id-${1#e2e-daemon-}"; }
  e2e_client_call() { echo '{"rows": [{"id": "id-0", "status": "online"}, {"id": "id-1", "status": "online"}, {"id": "id-2", "status": "online"}]}'; }
  e2e_ns_kubectl() {
    echo "$*" >>"$tok_log"
    case "$*" in *"get pods"*) printf 1:true ;; esac
  }
  # shellcheck source=../e2e/e2e-kind-daemons.sh
  . "$ROOT/scripts/e2e/e2e-kind-daemons.sh"
  tok_daemons && echo "ids=$MICOLD_E2E_DAEMON_IDS"
)"
rc=$? out="$tok_out" calls="$tok_log"
check "three daemons are added and named to the suites" '[ "$rc" -eq 0 ] && grep -qx "ids=id-0,id-1,id-2" <<<"$out"'
check "the third daemon alone announces only sessions, before every start gate (#2838)" \
  '[ "$(grep -c "set env" "$calls")" -eq 1 ] && grep -q "set env deployment/micold-id-2 -c daemon MICOLD_LINK_CAPABILITIES=sessions" "$calls" && [ "$(grep -n "set env" "$calls" | cut -d: -f1)" -lt "$(grep -n -m1 "session.start_gate" "$calls" | cut -d: -f1)" ]'
check "every daemon gets the warn start gate" '[ "$(grep -c "session.start_gate" "$calls")" -eq 3 ]'

echo
if [ "$failures" -ne 0 ]; then
  echo "e2e-kind: $failures of $cases case(s) failed"
  exit 1
fi
echo "e2e-kind: all $cases cases passed"
