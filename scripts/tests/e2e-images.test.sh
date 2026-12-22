#!/usr/bin/env bash
# #2473: the e2e images are built once (scripts/e2e-images.sh, CI's `e2e-images` job) and every e2e job
# loads them (scripts/lib/e2e-prebuilt.sh, MICOLD_E2E_PREBUILT=1). Drives both with a stub docker and
# zstd on PATH, then checks the shape of ci.yml: who needs the job, who loads the artifact, and that
# every e2e suite and the seeded-breakage matrix run in exactly one kube-e2e shard.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/e2e-images.sh"
LIB="$ROOT/scripts/lib/e2e-prebuilt.sh"
CI="$ROOT/.github/workflows/ci.yml"

failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }
check() { if eval "$2"; then ok "$1"; else fail "$1 (rc $rc; out: $out; calls: $(tr '\n' '|' <"$calls" 2>/dev/null))"; fi; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
stubs="$work/bin"
mkdir -p "$stubs"
calls="$work/calls.log"
rc=0
out=""

# docker records its argv; `save` writes bytes to stdout, `image inspect` fails while STUB_MISSING is set.
cat >"$stubs/docker" <<EOF
#!/usr/bin/env bash
echo "docker \$*" >>"$calls"
case "\$1 \$2" in
  "image inspect") [ -z "\${STUB_MISSING:-}" ] || exit 1 ;;
esac
case "\$1" in save) echo image-bytes ;; load) cat >/dev/null ;; esac
exit 0
EOF
cat >"$stubs/zstd" <<EOF
#!/usr/bin/env bash
echo "zstd \$*" >>"$calls"
# -o <file> writes stdin there; -dc <file> prints the file (no real compression).
case "\$*" in
  *"-o "*) cat >"\${@: -1}" ;;
  *"-dc "*) cat "\${@: -1}" ;;
esac
EOF
chmod +x "$stubs"/*

run() {
  : >"$calls"
  out="$(env PATH="$stubs:$PATH" E2E_IMAGES_DIR="$work/out" E2E_IMAGES_TARGET_DIR="$work/target" CARGO_HOME="$work/cargo" "$@" 2>&1)"
  rc=$?
}

# --- scripts/lib/e2e-prebuilt.sh --------------------------------------------------------------
# shellcheck source=../lib/e2e-prebuilt.sh
. "$LIB"
export PATH="$stubs:$PATH"
CONTAINER_RT=docker

: >"$calls"
MICOLD_E2E_PREBUILT="" e2e_image daemon micold-daemon:e2e echo built-it >"$work/o" 2>&1
rc=$?
out="$(cat "$work/o")"
check "switch unset: the build command runs and no image is tagged" '[ "$rc" -eq 0 ] && grep -qx "built-it" <<<"$out" && ! grep -q "^docker" "$calls"'

: >"$calls"
MICOLD_E2E_PREBUILT=1 e2e_image daemon micold-daemon:e2e echo built-it >"$work/o" 2>&1
rc=$?
out="$(cat "$work/o")"
check "MICOLD_E2E_PREBUILT=1: the prebuilt image is tagged as the wanted one and nothing is built" \
  '[ "$rc" -eq 0 ] && ! grep -q "built-it" <<<"$out" && grep -qx "docker tag micold-prebuilt/daemon:ci micold-daemon:e2e" "$calls"'

: >"$calls"
STUB_MISSING=1 MICOLD_E2E_PREBUILT=1 e2e_image fake-idp micold-fake-idp:e2e echo built-it >"$work/o" 2>&1
rc=$?
out="$(cat "$work/o")"
check "MICOLD_E2E_PREBUILT=1 with the image not loaded fails, naming it, and does not build" \
  '[ "$rc" -ne 0 ] && grep -q "micold-prebuilt/fake-idp:ci" <<<"$out" && ! grep -q "built-it" <<<"$out"'

# --- scripts/e2e-images.sh --------------------------------------------------------------------
run "$SCRIPT" nosuch
check "an unknown mode exits 2 with the usage" '[ "$rc" -eq 2 ] && grep -qi usage <<<"$out"'

run "$SCRIPT" compile
builder="$(sed -n 's/^FROM \(docker.io\/library\/rust:[^ ]*\) AS builder$/\1/p' "$ROOT/Dockerfile.orchestrator")"
check "compile: one container of the Dockerfile's own builder image, the source and the target dir mounted" \
  '[ "$rc" -eq 0 ] && [ -n "$builder" ] && [ "$(grep -c "^docker run" "$calls")" -eq 1 ] && grep -q "^docker run .*-v $ROOT:/src " "$calls" && grep -q -- "-v $work/target:/build/target" "$calls" && grep -q -- "$builder" "$calls"'
check "compile: both daemon builds (plain and auth-test-control) and the two fakes are built in the container" \
  'grep -q -- "--features auth-test-control" "$calls" && grep -q "micold-fake-github" "$calls" && grep -q "micold-fake-idp" "$calls" && grep -q -- "--locked" "$calls"'

# #2633: the daemon and fakes compile with --release but the workspace crates at opt-level 1 (dependencies
# keep release settings, so main's cache still holds them), installed from target/release.
check "compile: --release with the three workspace crates at opt-level 1, installed from target/release" \
  'grep -q -- "cargo build --release" "$calls" && grep -q -- "for crate in micold-core micold-daemon micold-e2e; do fast+=(--config \"profile.release.package.\$crate.opt-level=1\")" "$calls" && grep -q -- "--release --locked \"\${fast\[@\]}\"" "$calls" && grep -q "/build/target/release/micold-daemon" "$calls"'

run "$SCRIPT" build
check "build: five images, tagged micold-prebuilt/<key>:ci, from the prebuilt binaries" \
  '[ "$rc" -eq 0 ] && [ "$(grep -c "^docker build" "$calls")" -eq 5 ] && [ "$(grep -c -- "--build-arg BIN_SOURCE=prebuilt" "$calls")" -eq 5 ] && for k in orchestrator orchestrator-auth-test-control daemon fake-github fake-idp; do grep -q -- "-t micold-prebuilt/$k:ci " "$calls" || exit 1; done'
check "build: the e2e orchestrator takes the auth-test-control binary, the others the plain one" \
  'grep -- "-t micold-prebuilt/orchestrator-auth-test-control:ci " "$calls" | grep -q "PREBUILT_DIR=e2e-bin/auth-test-control" && grep -- "-t micold-prebuilt/orchestrator:ci " "$calls" | grep -q "PREBUILT_DIR=e2e-bin/plain" && grep -- "-t micold-prebuilt/daemon:ci " "$calls" | grep -q -- "--target daemon"'

run "$SCRIPT" save "$work/images.tar.zst"
check "save: every image into one zstd archive" \
  '[ "$rc" -eq 0 ] && [ -s "$work/images.tar.zst" ] && grep -q "^docker save " "$calls" && for k in orchestrator orchestrator-auth-test-control daemon fake-github fake-idp; do grep "^docker save " "$calls" | grep -q "micold-prebuilt/$k:ci" || exit 1; done && grep -q "^zstd " "$calls"'

printf 'image-bytes\n' >"$work/in.tar.zst"
run "$SCRIPT" load "$work/in.tar.zst"
check "load: the archive is decompressed into docker load" '[ "$rc" -eq 0 ] && grep -q "^zstd -d" "$calls" && grep -q "^docker load" "$calls"'
run "$SCRIPT" load "$work/missing.tar.zst"
check "load: a missing archive fails" '[ "$rc" -ne 0 ]'

# --- ci.yml ------------------------------------------------------------------------------------
# job_block <id>: the lines of one top-level job.
job_block() { awk -v id="  $1:" '$0 == id {on=1; print; next} on && /^  [a-z0-9-]+:/ {exit} on {print}' "$CI"; }

block="$(job_block e2e-images)"
check "ci.yml has an e2e-images job gated by run_e2e" '[ -n "$block" ] && grep -q "needs.classify.outputs.run_e2e == .true." <<<"$block" && grep -q "e2e-images.sh" <<<"$block"'
check "e2e-images saves the images as one artifact" 'grep -q "upload-artifact" <<<"$block" && grep -q "e2e-images" <<<"$block"'

for job in kube-e2e kube-prod-e2e kube-policy compose-example; do
  block="$(job_block "$job")"
  check "$job needs e2e-images, loads its artifact and requires its success" \
    'grep -qE "^    needs: \[.*e2e-images.*\]" <<<"$block" && grep -q "./.github/actions/load-e2e-images" <<<"$block" && grep -q "needs.e2e-images.result == .success." <<<"$block"'
  check "$job no longer builds Dockerfile.orchestrator itself" '! grep -q "Dockerfile.orchestrator" <<<"$block"'
done

gate="$(job_block ci-complete)"
check "ci-complete needs e2e-images and reads its result" 'grep -qE "^    needs: \[.*e2e-images.*\]" <<<"$gate" && grep -q "needs.e2e-images.result" <<<"$gate"'

# Every suite once: the matrix of kube-e2e, read as text (no YAML library needed).
shards="$(python3 -I - "$CI" "$ROOT/scripts/e2e-kind.sh" <<'PY'
import re, sys
ci = open(sys.argv[1]).read()
known = re.search(r'^KNOWN_SUITES="([^"]*)"', open(sys.argv[2]).read(), re.M).group(1).split()
m = re.search(r'^  kube-e2e:\n(.*?)^  [a-z0-9-]+:\n', ci, re.M | re.S)
body = m.group(1)
inc = body.split("include:", 1)[1].split("    steps:", 1)[0]
entries = [e for e in re.split(r'^\s+- shard: ', inc, flags=re.M) if e.strip()]
shards = []
for e in entries:
    name = e.split("\n", 1)[0].strip()
    kv = dict(re.findall(r'^\s+([a-z_]+): "?([^"\n#]*?)"?\s*(?:#.*)?$', e, re.M))
    shards.append((name, kv))
problems = []
suite_args = {}
matrix_shards = [n for n, kv in shards if kv.get("matrix") == "1"]
if len(matrix_shards) != 1:
    problems.append("the seeded-breakage matrix runs in %d shards: %s" % (len(matrix_shards), matrix_shards))
for name, kv in shards:
    for s in kv["suites"].split(","):
        args = kv.get(s + "_args", "")
        # By design a shard beside a suite's own: the pod, provisioner, listener and coordinator shards run `ops` again on their own release (#2492 M3, #1957 T040), and
        # the tokens shard runs `restart` whole (~35 s) because its pod-recovery case needs the tokens release (#2309)
        # and must follow the tokens `stateless::` tests on the same cluster (#2473, bug #2621).
        if not args and ((kv.get("pod_mode") == "1" or kv.get("provisioner") == "1" or kv.get("listener") == "1" or kv.get("coordinator") == "1") and s == "ops" or name == "tokens" and s == "restart"):
            suite_args.setdefault(s, [])
            continue
        suite_args.setdefault(s, []).append((name, args))
for s in known:
    if not suite_args.get(s):
        problems.append("suite %s runs in no shard" % s)
for s, runs in suite_args.items():
    if len(runs) > 1:
        # A suite split over shards: one libtest filter, the others its `--skip` complement.
        # #2633: a filter may list several libtest filters ("signin:: ops::a"); its complement then skips each
        # ("--skip signin:: --skip ops::a"). libtest matches substrings either way, so the two cover the suite.
        def skipped(a):
            w = a.split()
            if not w or w[0::2] != ["--skip"] * len(w[0::2]) or len(w) % 2:
                return None
            return sorted(w[1::2])
        filters = [sorted(a.split()) for _, a in runs if a and not a.startswith("--skip")]
        skips = [skipped(a) for _, a in runs if a.startswith("--skip")]
        if len(filters) != 1 or len(skips) != len(runs) - 1 or any(k != filters[0] for k in skips):
            problems.append("suite %s is split over %s without one filter and its --skip complement" % (s, runs))
# #2473, bug #2621: restart's pod-recovery case on the tokens release passes only after the tokens `stateless::`
# tests ran on the same cluster, so a shard with both suites must not skip them.
recovery = [(n, kv.get("tokens_args", "")) for n, kv in shards if {"restart", "tokens"} <= set(kv["suites"].split(","))]
if not recovery:
    problems.append("no shard runs restart with tokens: pod-recovery on the tokens release runs nowhere")
for name, targs in recovery:
    if targs not in ("", "stateless::"):
        problems.append("shard %s runs pod-recovery without the tokens stateless:: tests before it (#2621)" % name)
# #2830: the listener steps run in two parts (scripts/e2e-kind-listener.sh), each in exactly one shard.
parts = sorted(kv.get("listener_part", "") for _, kv in shards if kv.get("listener") == "1")
if parts != ["a", "b"]:
    problems.append("the listener shards run the parts %s, expected one of a and one of b" % parts)
print("\n".join(problems))
print("shards=%d" % len(shards))
PY
)"
check "every suite and the matrix run in exactly one kube-e2e shard (a split suite has a filter and its --skip complement)" \
  '[ "$(grep -v "^shards=" <<<"$shards")" = "" ]'
check "kube-e2e has at least the base, auth, tokens and pod shards" '[ "$(sed -n "s/^shards=//p" <<<"$shards")" -ge 4 ]'
# #2633: no kind shard's suite step runs past ~10 min: `auth` (25 tests, ~528 s on its own release) is split in two
# by module, one libtest filter and its `--skip` complement (the guard above proves they cover the whole suite).
check "the auth suite is split over two kube-e2e shards" \
  '[ "$(python3 -I - "$CI" <<'"'"'PY'"'"'
import re, sys
ci = open(sys.argv[1]).read()
body = re.search(r"^  kube-e2e:\n(.*?)^  [a-z0-9-]+:\n", ci, re.M | re.S).group(1)
inc = body.split("include:", 1)[1].split("    steps:", 1)[0]
print(len(re.findall(r"^\s+auth\d*_args:|^\s+suites: auth$", inc, re.M)))
PY
)" -ge 2 ]'
check "kube-e2e reads the auth shards' libtest arguments from MICOLD_E2E_ARGS_auth" 'grep -q "MICOLD_E2E_ARGS_auth: " "$CI"'

# #2633: the uninstrumented extras (core, build, timed + doctests, release checks) are a job of their own.
block="$(job_block test-extras)"
check "test-extras is its own job, needing only classify, on the test job's plan gate" \
  '[ -n "$block" ] && grep -qE "^    needs: classify$" <<<"$block" && grep -q "plan_rust == .true." <<<"$block" && grep -q "docs_only != .true." <<<"$block"'
check "test-extras runs the four extra steps" \
  '( for s in "render-free core" "Build (selected crates)" "timed history tests, doctests" "release-build checks"; do grep -q "$s" <<<"$block" || exit 1; done )'
tblock="$(job_block test)"
check "the test job no longer runs the extras" \
  '! grep -q "render-free core" <<<"$tblock" && ! grep -q "Build (selected crates)" <<<"$tblock" && grep -q "with coverage" <<<"$tblock"'
check "ci-complete needs test-extras and reads its result" 'grep -qE "^    needs: \[.*test-extras.*\]" <<<"$gate" && grep -q "needs.test-extras.result" <<<"$gate"'

# #2826: the e2e jobs are planned by path; the web client matrix takes its browsers from the plan.
cblock="$(job_block classify)"
check "classify takes run_e2e and the per-job e2e outputs from the plan" \
  'for o in run_e2e e2e_kube e2e_prod e2e_policy e2e_compose e2e_sandbox browsers; do grep -q "echo \"$o=" <<<"$cblock" || exit 1; done'
check "client-e2e is one job per browser, the browsers taken from the plan" \
  'b="$(job_block client-e2e)"; grep -q "needs.classify.outputs.browsers" <<<"$b" && grep -q -- "--project=\${{ matrix.browser }}" <<<"$b" && grep -q "name: client-e2e-\${{ matrix.browser }}" <<<"$b"'
check "the kind jobs skip a leg the plan does not select, step by step" \
  'for j in kube-e2e kube-prod-e2e; do b="$(job_block $j)"; grep -q "ci-plan-select.sh e2e-shard $j" <<<"$b" && grep -q "steps.pick.outputs.run" <<<"$b" || exit 1; done'
check "every kube-e2e matrix shard is one the plan can select (KUBE_SHARDS in ci-plan.sh), and the reverse (#2830)" \
  'm="$(job_block kube-e2e | sed -n "s/^          - shard: //p" | sort | tr "\n" " ")"; p="$(sed -n "s/^KUBE_SHARDS=\"\(.*\)\"$/\1/p" "$ROOT/scripts/ci-plan.sh" | tr " " "\n" | sort | tr "\n" " ")"; [ -n "$m" ] && [ "$m" = "$p" ]'
check "no job runs the real-stack web e2e, the sshd remote daemon or the musl bundle any more" \
  '! grep -qE "^  (client-e2e-stack|ssh-remote|linux-daemons):" "$ROOT/.github/workflows/ci.yml"'

check "the harness reads MICOLD_E2E_ARGS_<suite> for a suite's extra libtest arguments" 'grep -q "MICOLD_E2E_ARGS_" "$ROOT/scripts/e2e-kind.sh"'

echo
if [ "$failures" -ne 0 ]; then
  echo "e2e-images: $failures of $cases case(s) failed"
  exit 1
fi
echo "e2e-images: all $cases cases passed"
