#!/usr/bin/env bash
# Run the orchestrator end-to-end suites on a throwaway kind cluster (#1981/#1984, FR-008, FR-013,
# FR-014). `mise run e2e-kind` and CI's `kube-e2e` job run this. Needs docker or podman
# (MICOLD_CONTAINER_RUNTIME picks; scripts/container-runtime.sh), kind, kubectl, helm and cargo on PATH (scripts/install-kube-tools.sh pins kind, kubectl and helm). Linux amd64 only:
# anywhere else it prints a skip line and exits 0.
#
# Flow: delete-then-create the cluster, build Dockerfile.orchestrator, `kind load` it, install the
# chart with ci/e2e.yaml and --wait, then one `cargo test -p micold-e2e --test <suite>` per suite
# with MICOLD_E2E=1 MICOLD_E2E_REQUIRED=1, in KNOWN_SUITES order (restart before link: it expects an
# empty registry). Two steps follow in the same cluster (#1985):
#   auth     #1733: after the other suites, `helm upgrade` with ci/auth.yaml (the client API, the
#            AUTH_TEST_CONTROL hook of the `auth-test-control` image build), then `--test auth`; the suite
#            reinstalls a loopback fresh-install release in its own namespace
#            (scripts/e2e-fresh-release.sh, namespace <ns>-fresh) for the owner-creation case, and a
#            provider sign-in release (scripts/e2e-signin-release.sh, namespace <ns>-signin: GitHub and
#            Google against the fake identity provider of deploy/e2e/fake-idp.yaml, #1733 M2), and a
#            bind-rule release (scripts/e2e-bindrule-release.sh, namespace <ns>-bindrule: every pod
#            address, no provider, never Ready, #1733 M4).
#   tokens   #2126: after the other suites, `helm upgrade` with ci/auth.yaml, ci/listener.yaml and ci/tokens.yaml
#            (postgres token store, the listener; the fake GitHub from deploy/e2e/fake-github.yaml), three daemons
#            added as pods (scripts/e2e-kind-daemons.sh, namespace <ns>-sessions; needs websocat and jq), then
#            `--test tokens`; the daemon image is
#            smoke-tested first (scripts/image-smoke.sh: every binary of scripts/image-binaries.list).
#   access   #2816: on the tokens release too, after `coordinator`: `--test access` (a worker's gh, commit, merge and push).
#   refusal  after the other suites: `helm upgrade` with ci/corrupt-registry.yaml (no --wait: the pod
#            must never be Ready), then `--test refusal`.
#   provisioner  #1957 T040: with MICOLD_E2E_PROVISIONER=1, after the other suites: `helm upgrade` with
#            ci/auth.yaml + ci/provisioner.yaml (postgres in the release, the sessions namespace
#            $MICOLD_E2E_PROVISIONER_NAMESPACE, default <ns>-sessions), sign in as the owner (a local access link
#            minted in the orchestrator pod), add and start a pod daemon over the client API with websocat
#            (needs websocat and jq; scripts/install-kube-tools.sh pins websocat), wait for it to run, then
#            stop, remove and the kube-system refusal below. Without the variable the block prints a skip line.
#   listener #2689: with MICOLD_E2E_LISTENER=1, after the other suites: CRDs applied, ci/listener.yaml
#            installed, the listener's steps A1..A10 and the leak check (scripts/e2e-kind-listener.sh);
#            MICOLD_E2E_LISTENER_PART=a or b runs half of them (#2830, one shard of the full set each), unset runs all
#   units        #2286: MICOLD_E2E_UNITS=1 beside MICOLD_E2E_COORDINATOR=1 also runs scripts/e2e-kind-units.sh on the unit of C5
#   coordinator  #2460: with MICOLD_E2E_COORDINATOR=1, after the other suites: CRDs applied,
#            ci/listener.yaml + ci/coordinator.yaml installed, coordinators' dedicated pods, steps C4..C6
#            (scripts/e2e-kind-coordinator.sh)
#   matrix   SC-003, with the default selection or MICOLD_E2E_MATRIX=1: for each seeded breakage
#            (command user volume dataDir opsPort) uninstall the release (this deletes its PVC, so a
#            corrupt registry.json cannot leak: fresh_release), install it with `--set testing.breakage=<v>` and
#            run ops, restart and link until one fails; it must be the suite meant to catch it (volume: restart, the rest: ops). Otherwise the run fails.
# On failure the pods, describe output, events and container logs go to the log dir; the cluster
# is deleted at exit unless MICOLD_E2E_KEEP=1.
# Environment: specs/1981-kube-e2e/contracts/harness-env.md, docs/development/kube-e2e.md.
#
#   MICOLD_E2E_CLUSTER    kind cluster name (micold-e2e)
#   MICOLD_E2E_NAMESPACE  namespace of the release (micold-e2e)
#   MICOLD_E2E_SUITES     comma list of suites (every directory under crates/micold-e2e/tests)
#   MICOLD_E2E_MATRIX     1 runs the seeded-breakage matrix with a chosen selection, 0 skips it
#   MICOLD_E2E_KEEP=1     keep the cluster afterwards
#   MICOLD_E2E_LOG_DIR    failure logs (target/e2e-logs/<cluster>)
#   MICOLD_E2E_ARGS_<suite>  extra libtest arguments of that suite's cargo test (a filter, or `--skip <filter>`)
#   MICOLD_E2E_SET        pr or full (#2850): only the tests scripts/ci-kind-checks.txt declares for pull requests, or all but those; unset runs both.
#                         `pr` also leaves out the script steps declared for the full set (#2852)
#   MICOLD_E2E_PREBUILT=1    #2473: tag the images CI's `e2e-images` job built (scripts/e2e-images.sh) instead of building them
# Exit status is the suites'.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CHART="$ROOT/deploy/helm/micold"
KNOWN_SUITES="ops restart link auth tokens coordinator access workers refusal network ui"
# Placeholder suites: name:blocking issue. Listed as skipped, no cargo test run (FR-013).
PLACEHOLDERS="network:#1732 ui:#1954"
BREAKAGES="command user volume dataDir opsPort"
IMAGE_REPO=ghcr.io/jaroslawherod/micold-orchestrator
IMAGE_TAG=e2e
IMAGE="$IMAGE_REPO:$IMAGE_TAG"

say() { echo "e2e-kind: $*"; }

if [ "$(uname -s)-$(uname -m)" != Linux-x86_64 ]; then
  say "skip: kind e2e runs on Linux amd64 only, this is $(uname -s)-$(uname -m)"
  exit 0
fi

# shellcheck source=container-runtime.sh
. "$ROOT/scripts/container-runtime.sh"
# shellcheck source=lib/e2e-prebuilt.sh
. "$ROOT/scripts/lib/e2e-prebuilt.sh"
# shellcheck source=lib/kind-checks.sh
. "$ROOT/scripts/lib/kind-checks.sh"
detect_container_runtime || { say "needed: docker or podman, kind, kubectl, helm, cargo" >&2; exit 1; }
for tool in kind kubectl helm cargo; do
  command -v "$tool" >/dev/null 2>&1 || { say "$tool is not installed (needed: docker or podman, kind, kubectl, helm, cargo)" >&2; exit 1; }
done

cluster="${MICOLD_E2E_CLUSTER:-micold-e2e}"
ns="${MICOLD_E2E_NAMESPACE:-micold-e2e}"
log_dir="${MICOLD_E2E_LOG_DIR:-$ROOT/target/e2e-logs/$cluster}"
# #2689: the shared client-API and kubectl helpers (e2e_client_call, e2e_owner_signin, ...).
CLUSTER="$cluster"
NS="$ns"
# shellcheck source=e2e-kind-common.sh
. "$ROOT/scripts/e2e-kind-common.sh"
say() { echo "e2e-kind: $*"; }

if [ -n "${MICOLD_E2E_SUITES:-}" ]; then
  IFS=, read -r -a chosen <<<"$MICOLD_E2E_SUITES"
  matrix="${MICOLD_E2E_MATRIX:-0}"
else
  chosen=()
  for d in "$ROOT"/crates/micold-e2e/tests/*/; do
    # `policy` (scripts/e2e-kind-policy.sh) and `gateway` (scripts/e2e-kind-prod.sh) run on clusters of their own (#1740 M5).
    # `edge` (#2051) needs a second cluster for the edge release and skips without it.
    case "$(basename "$d")" in policy | gateway | edge) continue ;; esac
    [ -f "$d/main.rs" ] && chosen+=("$(basename "$d")")
  done
  matrix="${MICOLD_E2E_MATRIX:-1}"
fi
for s in "${chosen[@]}"; do
  case " $KNOWN_SUITES " in
    *" $s "*) ;;
    *) say "unknown suite '$s' (known: $KNOWN_SUITES)" >&2; exit 2 ;;
  esac
done
# Run in KNOWN_SUITES order whatever the order given.
suites=()
for k in $KNOWN_SUITES; do
  case " ${chosen[*]} " in *" $k "*) suites+=("$k") ;; esac
done
[ "${#suites[@]}" -gt 0 ] || { say "no suite to run" >&2; exit 2; }

collect_logs() {
  mkdir -p "$log_dir"
  kubectl --context "kind-$cluster" -n "$ns" get pods -o wide >"$log_dir/pods.txt" 2>&1 || true
  kubectl --context "kind-$cluster" -n "$ns" describe pods >"$log_dir/describe.txt" 2>&1 || true
  kubectl --context "kind-$cluster" -n "$ns" get events --sort-by=.lastTimestamp >"$log_dir/events.txt" 2>&1 || true
  kubectl --context "kind-$cluster" -n "$ns" logs --all-containers --prefix --tail=500 \
    -l app.kubernetes.io/instance=micold >"$log_dir/logs.txt" 2>&1 || true
  say "failure logs in $log_dir"
}

cleanup() {
  local rc=$?
  # A build or the cluster create still running (a failed sibling ended the run): stop it first.
  local j
  for j in $(jobs -p); do
    pkill -P "$j" 2>/dev/null || true
    kill "$j" 2>/dev/null || true
  done
  wait 2>/dev/null || true
  [ -z "${par_dir:-}" ] || rm -rf "$par_dir"
  [ "$rc" -eq 0 ] || collect_logs
  if [ "${MICOLD_E2E_KEEP:-}" = 1 ]; then
    say "cluster $cluster kept (MICOLD_E2E_KEEP=1); delete it with: kind delete cluster --name $cluster"
  else
    kind delete cluster --name "$cluster" >/dev/null 2>&1 || true
  fi
  exit "$rc"
}

# Delete first: a cluster left by an earlier run under this name is replaced, never doubled.
kind delete cluster --name "$cluster" >/dev/null 2>&1 || true
trap cleanup EXIT

# The cluster and every image build are independent (#2427): run them at the same time, so the
# job pays for the slowest (the orchestrator image) and not for their sum. Each one's output goes
# to its own file and is printed whole, in order, once they all ended.
DAEMON_IMAGE="micold-daemon:$IMAGE_TAG"
FAKE_IMAGE="micold-fake-github:$IMAGE_TAG"
IDP_IMAGE="micold-fake-idp:$IMAGE_TAG"
want_tokens=0
# #2778 M2: the coordinator suite drives real daemons through the client API, so it runs on the tokens release;
# #2816: so does the access suite.
case " ${suites[*]} " in *" tokens "* | *" coordinator "* | *" access "*) want_tokens=1 ;; esac
want_prov=0
# #2915: the workers suite has a release of its own (scripts/e2e-kind-workers.sh), with the same images and the CA.
want_workers=0
case " ${suites[*]} " in *" workers "*) want_workers=1 ;; esac
if [ "$want_workers" = 1 ]; then
  command -v openssl >/dev/null 2>&1 || { say "openssl is not installed (needed for the workers suite: the CA and link certificate)" >&2; exit 1; }
fi
[ "${MICOLD_E2E_PROVISIONER:-0}" = 1 ] && want_prov=1
if [ "$want_prov" = 1 ]; then
  command -v openssl >/dev/null 2>&1 || { say "openssl is not installed (needed for MICOLD_E2E_PROVISIONER=1: the CA and link certificate)" >&2; exit 1; }
fi
want_lis=0
# The coordinator shard runs on the listener's release: the same images and the CA.
if [ "${MICOLD_E2E_LISTENER:-0}" = 1 ] || [ "${MICOLD_E2E_COORDINATOR:-0}" = 1 ]; then
  want_lis=1
  command -v openssl >/dev/null 2>&1 || { say "openssl is not installed (needed for MICOLD_E2E_LISTENER=1 or MICOLD_E2E_COORDINATOR=1: the CA and link certificate)" >&2; exit 1; }
fi
want_auth=0
case " ${suites[*]} " in *" auth "*) want_auth=1 ;; esac

par_dir="$(mktemp -d "${TMPDIR:-/tmp}/micold-e2e-par-XXXXXX")"
par_names=()
par_pids=()
# par_start <name> <command...>: run the command in the background, output to $par_dir/<name>.log.
par_start() {
  local name="$1"
  shift
  "$@" >"$par_dir/$name.log" 2>&1 &
  par_names+=("$name")
  par_pids+=("$!")
}
# image_build <image> <prebuilt key> [target]: `build` of Dockerfile.orchestrator (the e2e image gets the
# auth-test-control feature; the others are the real targets), or with MICOLD_E2E_PREBUILT=1 (#2473, CI)
# the image the `e2e-images` job built (scripts/lib/e2e-prebuilt.sh).
image_build() {
  local image="$1" key="$2" target="${3:-}" args=(--build-arg CARGO_FEATURES=auth-test-control)
  [ -z "$target" ] || args=(--target "$target")
  e2e_image "$key" "$image" "$ROOT/scripts/build-lock.sh" "$CONTAINER_RT" build -f "$ROOT/Dockerfile.orchestrator" \
    "${args[@]}" -t "$image" "$ROOT"
}

# One job builds the images one after the other: they share the Dockerfile's cargo cache mounts,
# so the daemon and fake images reuse what the orchestrator build compiled (2:11 for the daemon
# image against 10 min when the builds ran side by side on the 4-core runner, #2427: they split the
# cores and could not share a mount, which also fails with "File exists" in the registry).
build_images() {
  image_build "$IMAGE" orchestrator-auth-test-control || return 1
  if [ "$want_tokens" = 1 ] || [ "$want_prov" = 1 ] || [ "$want_lis" = 1 ] || [ "$want_workers" = 1 ]; then
    image_build "$DAEMON_IMAGE" daemon daemon || return 1
  fi
  if [ "$want_tokens" = 1 ] || [ "$want_workers" = 1 ]; then
    image_build "$FAKE_IMAGE" fake-github fake-github || return 1
  fi
  # The auth suite's sign-in release needs the fake identity provider (#1733 M2).
  if [ "$want_auth" = 1 ]; then
    image_build "$IDP_IMAGE" fake-idp fake-idp || return 1
  fi
}

extra=""
if [ "$want_tokens" = 1 ]; then
  command -v openssl >/dev/null 2>&1 || { say "openssl is not installed (needed for the tokens release: the CA and link certificate)" >&2; exit 1; }
fi
[ "$want_tokens" = 1 ] && extra="$extra, $DAEMON_IMAGE, $FAKE_IMAGE"
[ "$want_tokens" = 0 ] && { [ "$want_prov" = 1 ] || [ "$want_lis" = 1 ]; } && extra="$extra, $DAEMON_IMAGE"
[ "$want_tokens" = 0 ] && [ "$want_workers" = 1 ] && extra="$extra, $DAEMON_IMAGE, $FAKE_IMAGE"
[ "$want_auth" = 1 ] && extra="$extra, $IDP_IMAGE"
say "creating kind cluster $cluster while building $IMAGE (with the auth-test-control feature: the e2e image only)$extra"
par_start cluster kind create cluster --name "$cluster" --wait 300s \
  --config "${MICOLD_E2E_KIND_CONFIG:-$ROOT/deploy/kind/e2e.yaml}"
par_start images build_images
par_rc=0
for i in "${!par_pids[@]}"; do
  step_rc=0
  wait "${par_pids[$i]}" || step_rc=$?
  say "${par_names[$i]}: $([ "$step_rc" -eq 0 ] && echo done || echo "FAILED ($step_rc)")"
  [ "$step_rc" -eq 0 ] || par_rc=1
  echo "::group::e2e-kind: ${par_names[$i]} output" >&2
  cat "$par_dir/${par_names[$i]}.log" >&2
  echo "::endgroup::" >&2
done
[ "$par_rc" -eq 0 ] || { mkdir -p "$log_dir"; cp "$par_dir"/*.log "$log_dir"/ 2>/dev/null || true; exit 1; }
rm -rf "$par_dir"; par_dir=""
kind_load_image "$cluster" "$IMAGE"
if [ "$want_tokens" = 1 ] || [ "$want_prov" = 1 ] || [ "$want_lis" = 1 ] || [ "$want_workers" = 1 ]; then
  kind_load_image "$cluster" "$DAEMON_IMAGE"
fi
if [ "$want_tokens" = 1 ] || [ "$want_workers" = 1 ]; then
  kind_load_image "$cluster" "$FAKE_IMAGE"
fi
if [ "$want_auth" = 1 ]; then
  kind_load_image "$cluster" "$IDP_IMAGE"
fi

# install_chart <wait|nowait> <timeout> [helm args...]: the e2e values, then the extra arguments.
install_chart() {
  local mode="$1" timeout="$2"
  shift 2
  local wait_args=()
  [ "$mode" = wait ] && wait_args=(--wait)
  helm upgrade --install micold "$CHART" -n "$ns" --create-namespace --kube-context "kind-$cluster" \
    -f "$CHART/ci/e2e.yaml" --set image.tag="$IMAGE_TAG" "$@" ${wait_args[@]+"${wait_args[@]}"} --timeout "$timeout"
}

# fresh_release: the release uninstalled and every claim left in its namespace deleted, so the next install starts from nothing
# (#2852: the steps a pull request runs in one job ran on a cluster each before). Uninstall removes the release's own PVC;
# deleting the others as well (postgres's) keeps a corrupt registry.json, or a database, from reaching the next steps.
fresh_release() {
  helm uninstall micold -n "$ns" --kube-context "kind-$cluster" --wait >/dev/null 2>&1 || true
  kubectl --context "kind-$cluster" -n "$ns" delete pvc --all --wait=true >/dev/null 2>&1 || true
}

# run_suite <suite> [test filter]: the suite's test target against the current release.
run_suite() {
  # #2473: MICOLD_E2E_ARGS_<suite> adds libtest arguments (a filter, `--skip <filter>`), which splits one
  # suite over two shards; the filter and its --skip complement keep every test in exactly one.
  local args_var="MICOLD_E2E_ARGS_$1" extra=()
  read -r -a extra <<<"${!args_var:-}"
  for p in $PLACEHOLDERS; do
    [ "${p%%:*}" = "$1" ] && { say "suite $1: skipped, blocked on ${p#*:}"; return 0; }
  done
  # #2850: the shard's half of the suite, from the declarations (scripts/ci-kind-checks.txt).
  local set_line set_args=()
  set_line="$(kind_set_args "$1" "${MICOLD_E2E_SET:-}" "${2:-}")" || exit 2
  read -r -a set_args <<<"$set_line"
  say "suite $1${MICOLD_E2E_SET:+ (set $MICOLD_E2E_SET)}"
  MICOLD_E2E=1 MICOLD_E2E_REQUIRED=1 MICOLD_E2E_NAMESPACE="$ns" MICOLD_E2E_CONTEXT="kind-$cluster" \
    MICOLD_E2E_FRESH_NAMESPACE="$ns-fresh" MICOLD_E2E_FRESH_REINSTALL="$ROOT/scripts/e2e-fresh-release.sh" \
    MICOLD_E2E_SIGNIN_NAMESPACE="$ns-signin" MICOLD_E2E_SIGNIN_REINSTALL="$ROOT/scripts/e2e-signin-release.sh" \
    MICOLD_E2E_BINDRULE_NAMESPACE="$ns-bindrule" MICOLD_E2E_BINDRULE_INSTALL="$ROOT/scripts/e2e-bindrule-release.sh" \
    MICOLD_E2E_IMAGE_TAG="$IMAGE_TAG" MICOLD_E2E_DAEMONS="${MICOLD_E2E_DAEMONS:-}" \
    MICOLD_E2E_DAEMON_IDS="${MICOLD_E2E_DAEMON_IDS:-}" MICOLD_E2E_SESSIONS_NAMESPACE="${sessions_ns:-$ns-sessions}" \
    e2e_suite "$1" --test-threads=1 ${2:+"$2"} ${extra[@]+"${extra[@]}"} ${set_args[@]+"${set_args[@]}"}
}

# The tokens suite's daemon image is smoke-tested before the release (#2126, FR-020): an image
# without a binary the daemon starts fails here, naming it.
if [ "$want_tokens" = 1 ]; then
  MICOLD_SMOKE_DAEMON_IMAGE="$DAEMON_IMAGE" "$ROOT/scripts/image-smoke.sh"
fi

say "installing the chart into namespace $ns"
if ! install_chart wait 180s; then
  say "the release did not become ready; pods:" >&2
  pods="$(kubectl --context "kind-$cluster" -n "$ns" get pods -o wide 2>&1 || true)"
  echo "$pods" >&2
  if grep -qE 'ImagePullBackOff|ErrImagePull|ErrImageNeverPull' <<<"$pods"; then
    say "ImagePullBackOff: the node could not pull $IMAGE; it should have been loaded with 'kind load image-archive' (scripts/container-runtime.sh)" >&2
  fi
  kubectl --context "kind-$cluster" -n "$ns" describe pods >&2 || true
  kubectl --context "kind-$cluster" -n "$ns" logs --all-containers --prefix --tail=50 \
    -l app.kubernetes.io/instance=micold >&2 || true
  exit 1
fi

say "running suites: ${suites[*]}"
rc=0
# note_rc <status>: the first failure is the run's exit status; the later steps still run, so one
# CI round reports everything.
note_rc() { [ "$rc" -ne 0 ] || rc=$1; }

for s in "${suites[@]}"; do
  [ "$s" = refusal ] && continue
  [ "$s" = tokens ] && continue
  [ "$s" = coordinator ] && continue
  [ "$s" = access ] && continue
  [ "$s" = workers ] && continue
  [ "$s" = auth ] && continue
  run_suite "$s" || note_rc $?
done

case " ${suites[*]} " in
  *" auth "*)
    say "upgrading with ci/auth.yaml: the client API and the AUTH_TEST_CONTROL hook"
    if install_chart wait 180s -f "$CHART/ci/auth.yaml"; then
      run_suite auth || note_rc $?
    else
      say "the auth release did not become ready; pods:" >&2
      kubectl --context "kind-$cluster" -n "$ns" get pods -o wide >&2 || true
      kubectl --context "kind-$cluster" -n "$ns" logs --all-containers --prefix --tail=100 \
        -l app.kubernetes.io/instance=micold >&2 || true
      note_rc 1
    fi
    ;;
esac

# make_ca_and_link_secrets <workdir>: a random CA (Secret micold-ca) and a link certificate it signs
# (Secret micold-link-tls) in $ns, as ci/provisioner.yaml names them. The CA
# files stay in <workdir> (ca.crt) for the caller's digest.
make_ca_and_link_secrets() {
  local w="$1"
  openssl req -x509 -newkey rsa:2048 -nodes -keyout "$w/ca.key" -out "$w/ca.crt" -days 2 -subj "/CN=micold e2e CA" 2>/dev/null &&
    openssl req -newkey rsa:2048 -nodes -keyout "$w/link.key" -out "$w/link.csr" -subj "/CN=micold-orchestrator-link" 2>/dev/null &&
    printf 'subjectAltName=DNS:micold-orchestrator-link,DNS:micold-orchestrator-link.%s.svc,DNS:micold-orchestrator-link.%s.svc.cluster.local\n' "$ns" "$ns" >"$w/link.ext" &&
    openssl x509 -req -in "$w/link.csr" -CA "$w/ca.crt" -CAkey "$w/ca.key" -CAcreateserial -out "$w/link.crt" -days 2 -extfile "$w/link.ext" 2>/dev/null &&
    kubectl --context "kind-$cluster" -n "$ns" create secret generic micold-ca --from-file=ca.key="$w/ca.key" --from-file=ca.crt="$w/ca.crt" &&
    kubectl --context "kind-$cluster" -n "$ns" create secret tls micold-link-tls --cert="$w/link.crt" --key="$w/link.key"
}

if [ "$want_tokens" = 1 ]; then
  if [ "$want_auth" = 1 ]; then
    # The auth suite's own releases go, their pods would use the node for nothing, and so do the daemons and users its and the
    # link suite's tests left in the release.
    kubectl --context "kind-$cluster" delete namespace "$ns-fresh" "$ns-signin" "$ns-bindrule" --ignore-not-found --wait=false >/dev/null 2>&1 || true
    fresh_release
  fi
  say "installing with ci/tokens.yaml: token store, provisioned daemons and the fake GitHub"
  tok_ns="$ns-sessions"
  # shellcheck source=e2e-kind-daemons.sh
  . "$ROOT/scripts/e2e-kind-daemons.sh"
  sed "s|micold-fake-github:local|$FAKE_IMAGE|" "$ROOT/deploy/e2e/fake-github.yaml" |
    kubectl --context "kind-$cluster" -n "$ns" apply -f - || note_rc $?
  kubectl --context "kind-$cluster" -n "$ns" wait pod/fake-github --for=condition=Ready --timeout=120s || note_rc $?
  if tok_release && tok_daemons && tok_files_pod; then
    case " ${suites[*]} " in *" tokens "*) run_suite tokens || note_rc $? ;; esac
    case " ${suites[*]} " in
      *" coordinator "*)
        tok_end_units || note_rc $?
        run_suite coordinator || note_rc $?
        ;;
    esac
    case " ${suites[*]} " in
      *" access "*)
        tok_end_units || note_rc $?
        run_suite access || note_rc $?
        ;;
    esac
    # #2309: the pod-recovery test of the restart suite needs the real daemons this release has;
    # on the plain e2e release it skips.
    case " ${suites[*]} " in
      *" restart "*)
        # #2621: whatever ran before, pod-recovery meets daemons with no crash backoff to wait out.
        tok_fresh_daemons || note_rc $?
        MICOLD_E2E_DAEMONS=1 run_suite restart pod_recovery || note_rc $?
        # #1742: SIGTERM drains the orchestrator inside the grace period; it needs the client API
        # and the real daemons too, and runs after the recovery test, which deletes the pod itself.
        MICOLD_E2E_DAEMONS=1 run_suite restart shutdown || note_rc $?
        ;;
    esac
  else
    say "the tokens release or its daemons did not come up; pods:" >&2
    kubectl --context "kind-$cluster" -n "$ns" get pods -o wide >&2 || true
    kubectl --context "kind-$cluster" -n "$ns" describe pods >&2 || true
    kubectl --context "kind-$cluster" -n "$ns" logs --all-containers --prefix --tail=100 \
      -l app.kubernetes.io/instance=micold >&2 || true
    note_rc 1
  fi
  kubectl --context "kind-$cluster" -n "$ns" delete pod orchestrator-files --ignore-not-found --wait=true >/dev/null 2>&1 || true
  # The owner sign-in's port-forward that added the daemons.
  [ -z "${E2E_PF_PID:-}" ] || kill "$E2E_PF_PID" 2>/dev/null || true
  E2E_PF_PID=""
fi

# The provisioner's add, start, stop, remove and permission boundary (#1957 T040, spec US1 scenario 7,
# US2): with MICOLD_E2E_PROVISIONER=1 the release is upgraded with ci/provisioner.yaml, the owner adds
# and starts a pod daemon over the client API (websocat, jq), then it is stopped and removed. Each step
# asserts through kubectl, in the sessions namespace $prov_ns. A caller that already has a provisioned
# daemon sets MICOLD_E2E_CLIENT_URL (ws://...), MICOLD_E2E_OWNER_TOKEN (an access token) and
# MICOLD_E2E_PROV_DAEMON (its id) and skips the setup.
if [ "${MICOLD_E2E_PROVISIONER:-0}" = 1 ]; then
  prov_ns="${MICOLD_E2E_PROVISIONER_NAMESPACE:-$ns-sessions}"
  provk() { e2e_ns_kubectl "$prov_ns" "$@"; }
  prov_fail() { say "provisioner: $*" >&2; note_rc 1; }
  prov_call() { e2e_client_call "$@"; }
  prov_pf_pid=""
  prov_setup() {
    kubectl --context "kind-$cluster" create namespace "$prov_ns" >/dev/null 2>&1 || true
    # The orchestrator needs the CA and the link certificate (ci/provisioner.yaml: the enrollment and
    # link listeners): the first run of this suite had neither, built no provisioning service and
    # refused every add with kind_unavailable. The tokens release may have made them already.
    if ! kubectl --context "kind-$cluster" -n "$ns" get secret micold-ca micold-link-tls >/dev/null 2>&1; then
      kubectl --context "kind-$cluster" -n "$ns" delete secret micold-ca micold-link-tls --ignore-not-found >/dev/null 2>&1 || true
      local provwork
      provwork="$(mktemp -d "${TMPDIR:-/tmp}/micold-e2e-prov-XXXXXX")"
      make_ca_and_link_secrets "$provwork" || { rm -rf "$provwork"; return 1; }
      rm -rf "$provwork"
    fi
    # postgres in the release replaces ci/provisioner.yaml's external Secret (no database in kind).
    install_chart wait 300s -f "$CHART/ci/auth.yaml" -f "$CHART/ci/provisioner.yaml" \
      --set database.existingSecret=null --set postgres.enabled=true \
      --set "provisioner.namespace=$prov_ns" --set provisioner.advertiseUrl= || return 1
    e2e_owner_signin "$ns" || return 1
    prov_pf_pid="$E2E_PF_PID"
    local added
    added="$(prov_call "{\"id\": 1, \"type\": \"add_provisioned_daemon\", \"name\": \"e2e\", \"settings\": {\"kind\": \"kubernetes\", \"image\": \"$DAEMON_IMAGE\", \"storage_size\": \"1Gi\", \"cpu_milli\": 250, \"memory_bytes\": 268435456}}")" || return 1
    MICOLD_E2E_PROV_DAEMON="$(jq -r '.row.id // empty' <<<"$added")"
    [ -n "$MICOLD_E2E_PROV_DAEMON" ] || { say "provisioner: add answered: $added" >&2; return 1; }
    export MICOLD_E2E_PROV_DAEMON
    prov_call "{\"id\": 2, \"type\": \"start_provisioned_daemon\", \"daemon\": \"$MICOLD_E2E_PROV_DAEMON\"}" >/dev/null || return 1
    local state=""
    for i in $(seq 1 60); do
      state="$(prov_call "{\"id\": 3, \"type\": \"list_provisioned_daemons\"}" | jq -r --arg d "$MICOLD_E2E_PROV_DAEMON" '.rows[]? | select(.id == $d) | .state')"
      [ "$state" = running ] && return 0
      sleep 2
    done
    say "provisioner: the daemon is $state, not running, after the wait" >&2
    return 1
  }
  prov_wait_gone() { e2e_wait_gone "$prov_ns" "$@"; }
  if ! command -v websocat >/dev/null 2>&1 || ! command -v jq >/dev/null 2>&1; then
    prov_fail "needs websocat and jq on PATH (scripts/install-kube-tools.sh websocat)"
  elif [ -z "${MICOLD_E2E_PROV_DAEMON:-}" ] && ! prov_setup; then
    prov_fail "R1: the provisioned daemon did not come up (release, owner sign-in, add, start)"
    kubectl --context "kind-$cluster" -n "$ns" get pods -o wide >&2 || true
    provk get pods,pvc -o wide >&2 || true
  elif [ -z "${MICOLD_E2E_CLIENT_URL:-}" ] || [ -z "${MICOLD_E2E_OWNER_TOKEN:-}" ]; then
    prov_fail "needs MICOLD_E2E_CLIENT_URL and MICOLD_E2E_OWNER_TOKEN"
  else
    did="$MICOLD_E2E_PROV_DAEMON"
    sel="micold.dev/daemon=$did"

    # US3 scenario 2, FR-022, SC-007 (#1957 T047): an orchestrator restart leaves the pod alone (same
    # pod uid) and the daemon re-links by itself: listed running and online within 120 s.
    prov_online() {
      prov_call "{\"id\": 4, \"type\": \"list_daemons\"}" | jq -e --arg d "$did" '[.rows[]? | select(.id == $d and .status == "online")] | length == 1' >/dev/null
    }
    prov_back() {
      local i st
      for i in $(seq 1 60); do
        st="$(prov_call "{\"id\": 3, \"type\": \"list_provisioned_daemons\"}" | jq -r --arg d "$did" '.rows[]? | select(.id == $d) | .state')"
        [ "$st" = running ] && prov_online && return 0
        sleep 2
      done
      say "provisioner: after the restart the daemon is ${st:-unlisted}, or not online" >&2
      # The row names the failed step and its cause: the only trace of a start that failed.
      prov_call "{\"id\": 3, \"type\": \"list_provisioned_daemons\"}" | jq -c --arg d "$did" '.rows[]? | select(.id == $d)' >&2 || true
      return 1
    }
    if ! prov_online; then
      prov_fail "R2: the started daemon $did is not online in list_daemons before the restart"
    else
      uid_before="$(provk get pod -l "$sel" -o jsonpath='{.items[0].metadata.uid}' 2>/dev/null)"
      say "provisioner: restarting the orchestrator; pod $uid_before must stay and re-link"
      orch_deploy="$(kubectl --context "kind-$cluster" -n "$ns" get deploy -l app.kubernetes.io/instance=micold,app.kubernetes.io/component=orchestrator -o name | head -n1)"
      kubectl --context "kind-$cluster" -n "$ns" rollout restart "$orch_deploy" >/dev/null &&
        kubectl --context "kind-$cluster" -n "$ns" rollout status "$orch_deploy" --timeout=300s >/dev/null ||
        prov_fail "R2: the orchestrator did not roll out again"
      E2E_PF_PID="$prov_pf_pid"
      if ! e2e_owner_signin "$ns"; then
        prov_fail "R2: owner sign-in after the orchestrator restart"
      else
        prov_pf_pid="$E2E_PF_PID"
        prov_back || prov_fail "R2: the daemon $did did not come back running and online after the orchestrator restart"
        uid_after="$(provk get pod -l "$sel" -o jsonpath='{.items[0].metadata.uid}' 2>/dev/null)"
        [ -n "$uid_before" ] && [ "$uid_before" = "$uid_after" ] ||
          prov_fail "R2: the restart touched the target: pod uid $uid_before became ${uid_after:-none}"
      fi
    fi

    # #2460 M1 steps C1 to C3: a coordinator's state area on this daemon (quickstart.md).
    # shellcheck source=e2e-kind-coordinator-area.sh
    . "$ROOT/scripts/e2e-kind-coordinator-area.sh"

    say "provisioner: the daemon $did is online; stopping it"
    prov_call "{\"id\": 10, \"type\": \"stop_provisioned_daemon\", \"daemon\": \"$did\", \"confirm_sessions\": []}" >/dev/null || prov_fail "R3: stop request failed"
    prov_wait_gone pod "$sel" || prov_fail "R3: the pod of $did is still there after stop"
    [ -n "$(provk get pvc -l "$sel" -o name 2>/dev/null)" ] || prov_fail "R3: the volume claim of $did was deleted by stop (it must remain)"

    say "provisioner: removing $did; pod, claim and Secrets must go"
    prov_call "{\"id\": 11, \"type\": \"remove_provisioned_daemon\", \"daemon\": \"$did\", \"confirm\": true}" >/dev/null || prov_fail "R4: remove request failed"
    for kind in pod pvc secret; do
      prov_wait_gone "$kind" "$sel" || prov_fail "R4: a $kind labelled $sel is left after remove"
    done

    # Scenario 7: the provisioner's own token is refused outside the sessions namespace.
    say "provisioner: a pod create in kube-system with the provisioner token must be refused"
    prov_sa="$(kubectl --context "kind-$cluster" -n "$ns" get sa -l app.kubernetes.io/instance=micold -o name | grep provisioner | head -n1 | cut -d/ -f2)"
    prov_token="$(kubectl --context "kind-$cluster" -n "$ns" create token "$prov_sa" 2>/dev/null || true)"
    if [ -z "$prov_token" ]; then
      prov_fail "R5: no token for the provisioner ServiceAccount"
    else
      api="$(kubectl --context "kind-$cluster" config view --minify -o jsonpath='{.clusters[0].cluster.server}')"
      code="$(curl -sk -o /dev/null -w '%{http_code}' -X POST "$api/api/v1/namespaces/kube-system/pods" \
        -H "Authorization: Bearer $prov_token" -H 'Content-Type: application/json' \
        -d '{"apiVersion":"v1","kind":"Pod","metadata":{"name":"e2e-forbidden"},"spec":{"containers":[{"name":"c","image":"busybox"}]}}')"
      [ "$code" = 403 ] || prov_fail "R5: pod create in kube-system answered $code, expected 403"
    fi
  fi
  [ -z "$prov_pf_pid" ] || kill "$prov_pf_pid" 2>/dev/null || true
  # The listener and the coordinators' pods are another backend: on a release of its own, not on this one's database.
  [ "$want_lis" = 0 ] || fresh_release
else
  say "provisioner e2e skipped (MICOLD_E2E_PROVISIONER not set)"
fi

# #2689: the crd backend's daemon listener (the `listener` shard; scripts/e2e-kind-listener.sh).
if [ "${MICOLD_E2E_LISTENER:-0}" = 1 ]; then
  # shellcheck source=e2e-kind-listener.sh
  . "$ROOT/scripts/e2e-kind-listener.sh"
else
  say "listener e2e skipped (MICOLD_E2E_LISTENER not set)"
fi

# #2460: coordinators' dedicated pods on the crd backend (the `coordinator` shard).
if [ "${MICOLD_E2E_COORDINATOR:-0}" = 1 ]; then
  # shellcheck source=e2e-kind-coordinator.sh
  . "$ROOT/scripts/e2e-kind-coordinator.sh"
else
  say "coordinator e2e skipped (MICOLD_E2E_COORDINATOR not set)"
fi

# #2915: workers in pods of their own, on a release of its own.
if [ "$want_workers" = 1 ]; then
  fresh_release
  # shellcheck source=e2e-kind-workers.sh
  . "$ROOT/scripts/e2e-kind-workers.sh"
fi

case " ${suites[*]} " in
  *" refusal "*)
    say "reinstalling with ci/corrupt-registry.yaml: the pod must never become Ready"
    case "$want_auth$want_tokens$want_prov$want_lis$want_workers" in *1*) fresh_release ;; esac
    install_chart nowait 60s -f "$CHART/ci/corrupt-registry.yaml" || note_rc $?
    run_suite refusal || note_rc $?
    ;;
esac

if [ "$matrix" = 1 ]; then
  say "seeded-breakage matrix: $BREAKAGES"
  for breakage in $BREAKAGES; do
    fresh_release
    say "breakage $breakage: install; the suites must fail"
    # `user` and `volume` come up, and `volume` has to: its suite is not the first. The others never do, so they get half the
    # wait; a sound release is Ready within 10 s of its install.
    case "$breakage" in user | volume) ready=60s ;; *) ready=30s ;; esac
    install_chart wait "$ready" --set "testing.breakage=$breakage" || say "breakage $breakage: not Ready (expected for most)"
    # Each breakage has the suite that must catch it: the first suite to fail has to be that one,
    # so an infrastructure failure elsewhere cannot pass for a catch.
    case "$breakage" in volume) expected=restart ;; *) expected=ops ;; esac
    failed=""
    for s in ops restart link; do
      run_suite "$s" || { failed="$s"; break; }
    done
    if [ "$failed" = "$expected" ]; then
      say "breakage $breakage: caught by suite $failed"
    elif [ -n "$failed" ]; then
      say "breakage $breakage: NOT caught by its suite: $failed failed first, expected $expected" >&2
      note_rc 1
    else
      say "breakage $breakage: NOT caught: ops, restart and link all passed against a deliberately wrong chart" >&2
      note_rc 1
    fi
  done
fi
exit "$rc"
