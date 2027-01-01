#!/usr/bin/env bash
# #2473: the e2e images are built once (scripts/e2e/e2e-images.sh, CI's `e2e-images` job) and every e2e job
# loads them (scripts/lib/e2e-prebuilt.sh, MICOLD_E2E_PREBUILT=1). Drives both with a stub docker and
# zstd on PATH, then checks the shape of ci.yml: who needs the job, who loads the artifact, and that
# every e2e suite and the seeded-breakage matrix run in exactly one kube-e2e shard. #2845: also that no
# test is left out without a word (a suite no script runs, a shard outside the plan, a timed test the
# coverage run skips and `test-extras` does not run).

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/e2e/e2e-images.sh"
LIB="$ROOT/scripts/lib/e2e-prebuilt.sh"
CI="$ROOT/.github/workflows/ci.yml"
SHARDS="$ROOT/scripts/ci/ci-kube-shards.json"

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

# e2e_suite (#2845): the prebuilt test binary in CI, cargo elsewhere. A copy of the tree's shape, so ROOT is ours.
tree="$work/tree"
mkdir -p "$tree/e2e-bin/tests" "$tree/crates/micold-e2e" "$tree/scripts/dev"
printf '#!/usr/bin/env bash\necho "locked $*"; exit "${STUB_RC:-0}"\n' >"$tree/scripts/dev/build-lock.sh"
printf '#!/usr/bin/env bash\necho "running ${STUB_TESTS:-3} tests"; echo "in $PWD: $*"; exit "${STUB_RC:-0}"\n' >"$tree/e2e-bin/tests/ops"
chmod +x "$tree/scripts/dev/build-lock.sh" "$tree/e2e-bin/tests/ops"
# suite [env...] -- <args>: e2e_suite in a script of its own; `after` in the output says the script went on.
suite() {
  local envs=()
  while [ "$1" != -- ]; do envs+=("$1"); shift; done
  shift
  out="$(env "${envs[@]}" ROOT="$tree" bash -c 'set -euo pipefail; . "$0"; rc=0; e2e_suite "$@" || rc=$?; echo "after $rc"' "$LIB" "$@" 2>&1)"
  rc=$?
}
suite MICOLD_E2E_PREBUILT= -- ops --test-threads=1 x
check "e2e_suite: switch unset runs cargo test under the build lock" 'grep -qx "locked cargo test -p micold-e2e --test ops -- --test-threads=1 x" <<<"$out" && grep -qx "after 0" <<<"$out"'
suite MICOLD_E2E_PREBUILT=1 -- ops --test-threads=1 x
check "e2e_suite: prebuilt runs the binary in the crate's directory, no cargo" 'grep -qx "in $tree/crates/micold-e2e: --test-threads=1 x" <<<"$out" && ! grep -q locked <<<"$out" && grep -qx "after 0" <<<"$out"'
suite MICOLD_E2E_PREBUILT=1 STUB_RC=101 -- ops
check "e2e_suite: a red suite returns its status" 'grep -qx "after 101" <<<"$out"'
suite MICOLD_E2E_PREBUILT=1 -- link
check "e2e_suite: a missing binary ends the script, naming it (the breakage matrix must not count it as a catch)" '[ "$rc" -eq 1 ] && grep -q "e2e-bin/tests/link is missing" <<<"$out" && ! grep -q "^after" <<<"$out"'
suite MICOLD_E2E_PREBUILT=1 STUB_TESTS=0 -- ops nosuch::
check "e2e_suite: a filter that matches no test ends the script" '[ "$rc" -eq 1 ] && grep -q "ran no test" <<<"$out" && ! grep -q "^after" <<<"$out"'

# --- scripts/e2e/e2e-images.sh --------------------------------------------------------------------
run "$SCRIPT" nosuch
check "an unknown mode exits 2 with the usage" '[ "$rc" -eq 2 ] && grep -qi usage <<<"$out"'

run "$SCRIPT" compile
builder="$(sed -n 's/^FROM \(docker.io\/library\/rust:[^ ]*\) AS builder$/\1/p' "$ROOT/packaging/orchestrator/Dockerfile")"
check "compile: one container of the Dockerfile's own builder image, the source and the target dir mounted" \
  '[ "$rc" -eq 0 ] && [ -n "$builder" ] && [ "$(grep -c "^docker run" "$calls")" -eq 1 ] && grep -q "^docker run .*-v $ROOT:/src " "$calls" && grep -q -- "-v $work/target:/build/target" "$calls" && grep -q -- "$builder" "$calls"'
check "compile: both daemon builds (plain and auth-test-control) and the three fakes are built in the container" \
  'grep -q -- "--features auth-test-control" "$calls" && grep -q "micold-fake-github" "$calls" && grep -q "micold-fake-idp" "$calls" && grep -q -- "--bin micold-fake-model" "$calls" && grep -qF "micold-fake-{github,idp,model}" "$calls" && grep -q -- "--locked" "$calls"'

# #2633: the daemon and fakes compile with --release but the workspace crates at opt-level 1 (dependencies
# keep release settings, so main's cache still holds them), installed from target/release.
check "compile: --release with the workspace crates at opt-level 1, installed from target/release" \
  'grep -q -- "cargo build --release" "$calls" && grep -q -- "for crate in micold-core micold-daemon micold-orchestrator micold-e2e; do fast+=(--config \"profile.release.package.\$crate.opt-level=1\")" "$calls" && grep -q -- "--release --locked \"\${fast\[@\]}\"" "$calls" && grep -q "/build/target/release/micold-daemon" "$calls"'

check "compile: every micold-e2e suite is built as a test binary in the same container, and a missing one fails" \
  'grep -q -- "for main in crates/micold-e2e/tests/\*/main.rs" "$calls" && grep -q -- "cargo test --locked --no-run -p micold-e2e" "$calls" && grep -q "built no test binary for the suite" "$calls"'

run "$SCRIPT" build
check "build: five images, tagged micold-prebuilt/<key>:ci, from the prebuilt binaries" \
  '[ "$rc" -eq 0 ] && [ "$(grep -c "^docker build" "$calls")" -eq 5 ] && [ "$(grep -c -- "--build-arg BIN_SOURCE=prebuilt" "$calls")" -eq 5 ] && for k in orchestrator orchestrator-auth-test-control daemon fake-github fake-idp; do grep -q -- "-t micold-prebuilt/$k:ci " "$calls" || exit 1; done'
check "build: the e2e orchestrator takes the auth-test-control binary, the others the plain one" \
  'grep -q "PREBUILT_DIR=e2e-bin/auth-test-control" < <(grep -- "-t micold-prebuilt/orchestrator-auth-test-control:ci " "$calls") && grep -q "PREBUILT_DIR=e2e-bin/plain" < <(grep -- "-t micold-prebuilt/orchestrator:ci " "$calls") && grep -q -- "--target daemon" < <(grep -- "-t micold-prebuilt/daemon:ci " "$calls")'

run "$SCRIPT" save "$work/images.tar.zst"
check "save: every image into one zstd archive" \
  '[ "$rc" -eq 0 ] && [ -s "$work/images.tar.zst" ] && grep -q "^docker save " "$calls" && for k in orchestrator orchestrator-auth-test-control daemon fake-github fake-idp; do grep -q "micold-prebuilt/$k:ci" < <(grep "^docker save " "$calls") || exit 1; done && grep -q "^zstd " "$calls"'

printf 'image-bytes\n' >"$work/in.tar.zst"
run "$SCRIPT" load "$work/in.tar.zst"
check "load: the archive is decompressed into docker load" '[ "$rc" -eq 0 ] && grep -q "^zstd -d" "$calls" && grep -q "^docker load" "$calls"'
run "$SCRIPT" load "$work/missing.tar.zst"
check "load: a missing archive fails" '[ "$rc" -ne 0 ]'

# The test binaries travel beside the images. The script finds e2e-bin/ from its own path: use a copy.
copy="$work/copy"
mkdir -p "$copy/scripts/lib" "$copy/e2e-bin/tests"
mkdir -p "$copy/scripts/e2e"; cp "$SCRIPT" "$copy/scripts/e2e/"; cp "$LIB" "$copy/scripts/lib/"
echo suite-bytes >"$copy/e2e-bin/tests/ops"; chmod +x "$copy/e2e-bin/tests/ops"
run "$copy/scripts/e2e/e2e-images.sh" save-tests "$work/tests.tar.zst"
saved=$rc
rm -rf "$copy/e2e-bin"
run "$copy/scripts/e2e/e2e-images.sh" load-tests "$work/tests.tar.zst"
check "save-tests and load-tests: the binaries come back, executable" '[ "$saved" -eq 0 ] && [ "$rc" -eq 0 ] && [ -x "$copy/e2e-bin/tests/ops" ] && grep -qx suite-bytes "$copy/e2e-bin/tests/ops"'
run "$SCRIPT" load-tests "$work/missing.tar.zst"
check "load-tests: a missing archive fails" '[ "$rc" -ne 0 ]'

# #3207: everything `compile` wrote travels as one file, for a later run with the same inputs.
mkdir -p "$copy/e2e-bin/plain" "$copy/e2e-bin/tests"
echo daemon-bytes >"$copy/e2e-bin/plain/micold-daemon"; chmod +x "$copy/e2e-bin/plain/micold-daemon"
run "$copy/scripts/e2e/e2e-images.sh" save-bin "$work/bin.tar.zst"
saved=$rc
rm -rf "$copy/e2e-bin"; mkdir -p "$copy/e2e-bin/stale"
run "$copy/scripts/e2e/e2e-images.sh" load-bin "$work/bin.tar.zst"
check "save-bin and load-bin: e2e-bin comes back as it was, executable, without what was there" \
  '[ "$saved" -eq 0 ] && [ "$rc" -eq 0 ] && [ -x "$copy/e2e-bin/plain/micold-daemon" ] && grep -qx daemon-bytes "$copy/e2e-bin/plain/micold-daemon" && [ ! -e "$copy/e2e-bin/stale" ]'
run "$SCRIPT" load-bin "$work/missing.tar.zst"
check "load-bin: a missing archive fails" '[ "$rc" -ne 0 ]'

# #3207: the suites compile beside the release builds. Runs the container's script here, with a stub cargo.
run "$SCRIPT" compile
inner="$work/inner"
mkdir -p "$inner/src/crates/micold-e2e/tests/ops" "$inner/target/release" "$inner/target/debug/deps" "$inner/bin"
touch "$inner/src/crates/micold-e2e/tests/ops/main.rs"
printf '#!/usr/bin/env bash\necho "1.0 (default)"\n' >"$inner/bin/rustup"
cat >"$inner/bin/cargo" <<EOF
#!/usr/bin/env bash
if [ "\$1" = test ]; then
  touch "$inner/suites-started"
  [ -z "\${STUB_SUITES_RC:-}" ] || { echo "suites broke"; exit "\$STUB_SUITES_RC"; }
  cp /bin/true "$inner/target/debug/deps/ops-1"
  echo "  Executable tests/ops/main.rs ($inner/target/debug/deps/ops-1)"
else
  # A release build waits for the suites' to start: one after the other, it never would.
  for _ in \$(seq 100); do [ -e "$inner/suites-started" ] && break; sleep 0.1; done
  [ -e "$inner/suites-started" ] || exit 9
  touch "$inner/target/release/"{micold-daemon,micold-fake-github,micold-fake-idp,micold-fake-model}
fi
EOF
chmod +x "$inner/bin/"*
awk '/^compile_script\(\) \{$/ {on=1; next} on && /^SH$/ {exit} on && !/cat <</' "$SCRIPT" |
  sed "s|/build/target|$inner/target|g; s|/src\b|$inner/src|g; s|=$inner/src/e2e-bin|=$inner/src/e2e-bin|; s|/tmp/e2e-|$inner/e2e-|g" >"$inner/compile.sh"
compile_inner() {
  rm -f "$inner/suites-started"
  out="$(cd "$inner/src" && env PATH="$inner/bin:$PATH" "$@" bash "$inner/compile.sh" 2>&1)"
  rc=$?
}
compile_inner
check "compile: the suites build while the release builds run, and both are installed" \
  '[ "$rc" -eq 0 ] && [ -x "$inner/src/e2e-bin/tests/ops" ] && [ -f "$inner/src/e2e-bin/plain/micold-daemon" ] && [ -f "$inner/src/e2e-bin/auth-test-control/micold-daemon" ] && grep -q "Executable tests/ops" <<<"$out"'
compile_inner STUB_SUITES_RC=101
check "compile: a failed suites build fails it, with its output" '[ "$rc" -eq 101 ] && grep -q "suites broke" <<<"$out"'

# --- ci.yml ------------------------------------------------------------------------------------
# job_block <id>: the lines of one top-level job.
job_block() { awk -v id="  $1:" '$0 == id {on=1; print; next} on && /^  [a-z0-9-]+:/ {exit} on {print}' "$CI"; }

block="$(job_block e2e-images)"
check "ci.yml has an e2e-images job gated by run_e2e" '[ -n "$block" ] && grep -q "needs.classify.outputs.run_e2e == .true." <<<"$block" && grep -q "e2e-images.sh" <<<"$block"'
check "e2e-images saves the images and the test binaries as one artifact" 'grep -q "upload-artifact" <<<"$block" && grep -q "e2e-images.sh save \"" <<<"$block" && grep -q "e2e-images.sh save-tests" <<<"$block"'
check "the action the kind jobs load it with unpacks both" 'grep -q "e2e-images.sh load \"" "$ROOT/.github/actions/load-e2e-images/action.yml" && grep -q "e2e-images.sh load-tests" "$ROOT/.github/actions/load-e2e-images/action.yml"'
# #2845: the chart job's image check runs on the image built here; the chart job builds its own only without it, or when
# the Dockerfile's compile stage has to be proven.
check "e2e-images runs the orchestrator image check on the prebuilt image" 'grep -q "chart-check.sh --image" <<<"$block" && grep -q "MICOLD_E2E_PREBUILT: \"1\"" <<<"$block"'
# Captured once: `job_block | grep -q` fails under pipefail when grep leaves before awk has written it all.
chart="$(job_block kube-chart)"
check "kube-chart builds the image only when e2e-images did not, or for its compile stage" \
  'grep -q "chart-check.sh --image" <<<"$chart" && grep -B4 "chart-check.sh --image" <<<"$chart" | grep "if: needs.classify.outputs.run_e2e != .true. || needs.classify.outputs.image_cold != .false." >/dev/null'

# #3060: the real claude of both daemon images loads the flow framework. It takes minutes, so it runs when what it proves changed.
check "e2e-images checks the flow framework in the prebuilt images, or kube-chart in images of its own" \
  'grep -B4 "flow-plugin-smoke.sh --images" <<<"$block" | grep "MICOLD_E2E_PREBUILT: \"1\"" >/dev/null && grep -B4 "flow-plugin-smoke.sh --images" <<<"$block" | grep "if: needs.classify.outputs.flow_images != .false." >/dev/null && grep -B4 "flow-plugin-smoke.sh --images" <<<"$chart" | grep "if: needs.classify.outputs.run_e2e != .true. && needs.classify.outputs.flow_images != .false." >/dev/null'
check "the flow image check runs when the framework, an image, the script or the model server changed" \
  'grep -qF -- "HEAD\" -- flow packaging scripts/checks/flow-plugin-smoke.sh scripts/checks/flow-plugin-smoke.py crates/micold-e2e/src/bin/micold-fake-model.rs crates/micold-e2e/src/sessions/fake_model.rs .github/workflows/ci.yml" "$CI"'

for job in kube-e2e kube-prod-e2e kube-policy compose-example; do
  block="$(job_block "$job")"
  check "$job needs e2e-images, loads its artifact and requires its success" \
    'grep -qE "^    needs: \[.*e2e-images.*\]" <<<"$block" && grep -q "./.github/actions/load-e2e-images" <<<"$block" && grep -q "needs.e2e-images.result == .success." <<<"$block"'
  check "$job no longer builds packaging/orchestrator/Dockerfile itself" '! grep -q "packaging/orchestrator/Dockerfile" <<<"$block"'
  check "$job compiles nothing (no toolchain, no cargo cache; #2845)" '! grep -qE "rust-toolchain|rust-cache|cargo " <<<"$block"'
done

gate="$(job_block ci-complete)"
check "ci-complete needs e2e-images and reads its result" 'grep -qE "^    needs: \[.*e2e-images.*\]" <<<"$gate" && grep -q "needs.e2e-images.result" <<<"$gate"'

# Every suite once: the matrix of kube-e2e, which is scripts/ci/ci-kube-shards.json through the plan (#2845).
shards="$(python3 -I - "$SHARDS" "$ROOT/scripts/e2e/e2e-kind.sh" <<'PY'
import json, re, sys
known = re.search(r'^KNOWN_SUITES="([^"]*)"', open(sys.argv[2]).read(), re.M).group(1).split()
shards = [(leg["shard"], leg) for leg in json.load(open(sys.argv[1]))["kube-e2e"]]
problems = []
suite_args = {}
# #2852: `chart` is the plan's word for it: on in the full set and when the chart changes (scripts/tests/ci-plan-select.test.sh).
matrix_shards = [n for n, kv in shards if kv.get("matrix") != "0"]
if len(matrix_shards) != 1 or [kv.get("matrix") for n, kv in shards if n == matrix_shards[0]] != ["chart"]:
    problems.append("the seeded-breakage matrix runs in %d shards: %s" % (len(matrix_shards), matrix_shards))
for name, kv in shards:
    for s in kv["suites"].split(","):
        args = kv.get(s + "_args", "")
        # #2850: `set` halves a suite by scripts/ci/ci-kind-checks.txt, `full` being the `--skip` of all that `pr` names.
        if "set" in kv:
            if args:
                problems.append("shard %s has a set and %s_args: one of the two" % (name, s))
            args = {"pr": "set:pr", "full": "--skip set:pr"}.get(kv["set"], "bad set " + kv["set"])
        # By design a shard beside a suite's own: the provisioning, listener and coordinator shards run `ops` again on their own release (#2492 M3, #1957 T040).
        if (kv.get("provisioner") == "1" or kv.get("listener") == "1" or kv.get("coordinator") == "1") and s == "ops":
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
if not any({"restart", "tokens"} <= set(kv["suites"].split(",")) for _, kv in shards):
    problems.append("no shard runs restart with tokens: pod-recovery on the tokens release runs nowhere")
# #2830: the listener steps run in two parts (scripts/e2e/e2e-kind-listener.sh), each in exactly one shard of the full set.
parts = sorted(kv.get("listener_part", "") for _, kv in shards if kv.get("listener") == "1" and kv.get("set") != "pr")
if parts != ["a", "b"]:
    problems.append("the listener shards run the parts %s, expected one of a and one of b" % parts)
print("\n".join(problems))
print("shards=%d" % len(shards))
PY
)"
check "every suite and the matrix run in exactly one kube-e2e shard (a split suite has a filter and its --skip complement)" \
  '[ "$(grep -v "^shards=" <<<"$shards")" = "" ]'
check "pod-recovery on the tokens release starts on new daemon pods, whatever ran before it (#2621)" \
  'awk "/tok_fresh_daemons [|][|]/ {f = NR} /run_suite restart pod_recovery/ {r = NR} END {exit !(f && f < r)}" "$ROOT/scripts/e2e/e2e-kind.sh"'
# #2852: the pull request set is two jobs; what they leave out is in the shards of the full set.
check "a pull request has two kube-e2e shards, core and provisioning" '[ "$(jq -c "[.[\"kube-e2e\"][] | select(.set == \"pr\") | .shard]" "$SHARDS")" = "[\"core\",\"provisioning\"]" ]'
# #2850: a pull request runs in `core` the auth tests declared for it, the full set runs `auth2` (the others) too; the guard above
# proves they cover the whole suite.
check "the auth suite is split over two kube-e2e shards" '[ "$(jq "[.[\"kube-e2e\"][] | select(.suites | split(\",\") | index(\"auth\"))] | length" "$SHARDS")" -eq 2 ]'
check "every setting of a shard reaches the harness" \
  'b="$(job_block kube-e2e)"; for k in $(jq -r "[.[\"kube-e2e\"][] | keys[]] | unique | .[]" "$SHARDS"); do [ "$k" = about ] || grep -q "matrix\.$k\b" <<<"$b" || { echo "no use of matrix.$k"; exit 1; }; done'
check "kube-e2e passes a shard's set to the harness as MICOLD_E2E_SET (#2850)" 'grep -qF "MICOLD_E2E_SET: \${{ matrix.set }}" "$CI"'

# #2633: the uninstrumented extras (build, timed + doctests, release checks) are a job of their own.
block="$(job_block test-extras)"
check "test-extras is its own job, needing only classify, on the test job's plan gate" \
  '[ -n "$block" ] && grep -qE "^    needs: classify$" <<<"$block" && grep -q "plan_rust == .true." <<<"$block" && grep -q "docs_only != .true." <<<"$block"'
check "test-extras runs the three extra steps" \
  '( for s in "Build (selected crates)" "timed history tests, doctests" "release-build checks"; do grep -q "$s" <<<"$block" || exit 1; done )'
tblock="$(job_block test)"
check "the test job no longer runs the extras" \
  '! grep -q "Build (selected crates)" <<<"$tblock" && ! grep -q "release-build checks" <<<"$tblock" && grep -q "with coverage" <<<"$tblock"'
# #2845: the core's tests run once (in `test`, with every selected crate), and the core alone is still compiled, by clippy.
check "the core tests run in one job, and lint compiles the core alone" \
  '! grep -qE "nextest run -p micold-core --all-targets" "$CI" && grep -q "clippy -p micold-core --all-targets" <<<"$(job_block lint)"'
check "one job builds, tests and checks diff coverage: no archive, no shard, no job behind it" \
  '! grep -q "nextest-archive\|--partition" "$CI" && grep -q "diff-coverage.py --lcov lcov.info" <<<"$tblock" && ! grep -qE "^  (test-build|diff-coverage):" "$CI" && grep -qE "^    needs: classify$" <<<"$tblock"'
# The coverage run skips NEXTEST_TIMED; test-extras runs it out of the test binaries it names, so each must be named there.
timed="$(sed -n "s/^  NEXTEST_TIMED: //p" "$CI")"
check "every timed test the coverage run leaves out is in a binary test-extras runs" \
  'n=0; for b in $(grep -oE "binary\(=[a-z0-9_]+\)" <<<"$timed" | sed "s/binary(=//; s/)//" | sort -u); do n=$((n + 1)); grep -q -- "--test $b " <<<"$block" || { echo "$b is not run"; exit 1; }; done; [ "$n" -gt 0 ]'
check "ci-complete needs test-extras and reads its result" 'grep -qE "^    needs: \[.*test-extras.*\]" <<<"$gate" && grep -q "needs.test-extras.result" <<<"$gate"'

# #2826: the e2e jobs are planned by path; the web client matrix takes its browsers from the plan.
cblock="$(job_block classify)"
check "classify takes run_e2e and the per-job e2e outputs from the plan" \
  'for o in run_e2e e2e_kube e2e_prod e2e_policy e2e_compose browsers; do grep -q "echo \"$o=" <<<"$cblock" || exit 1; done'
check "client-e2e is one job per browser, the browsers taken from the plan" \
  'b="$(job_block client-e2e)"; grep -q "needs.classify.outputs.browsers" <<<"$b" && grep -q -- "--project=\${{ matrix.browser }}" <<<"$b" && grep -q "name: client-e2e-\${{ matrix.browser }}" <<<"$b"'
# #2845: a leg the plan does not select never starts: the matrix is the plan's selection, so no step asks again.
check "the kind matrices are the legs the plan selects, and no leg starts only to stop" \
  'for p in kube-e2e:kube_matrix kube-prod-e2e:prod_matrix; do b="$(job_block "${p%%:*}")"; grep -q "include: \${{ fromJSON(needs.classify.outputs.${p#*:}) }}" <<<"$b" && grep -q "${p#*:}=\$(scripts/ci/ci-plan-select.sh e2e-matrix ${p%%:*})" <<<"$cblock" || exit 1; done; ! grep -q "steps.pick" "$CI"'
# No suite without a runner: each directory is run by e2e-kind.sh or by its own script. `edge` needs a second cluster and
# only skips itself anywhere else (#2051): the one known gap, named here so that a second one fails.
check "every micold-e2e suite is run by a kind script" \
  'known=" $(sed -n "s/^KNOWN_SUITES=\"\(.*\)\"/\1/p" "$ROOT/scripts/e2e/e2e-kind.sh") edge "; for d in "$ROOT"/crates/micold-e2e/tests/*/main.rs; do s="$(basename "$(dirname "$d")")"; case "$known" in *" $s "*) continue ;; esac; grep -q "e2e_suite $s " "$ROOT"/scripts/e2e/e2e-kind-*.sh || { echo "no script runs $s"; exit 1; }; done'
check "no job runs the real-stack web e2e, the sshd remote daemon or the musl bundle any more" \
  '! grep -qE "^  (client-e2e-stack|ssh-remote|linux-daemons|sandbox-runtime|real-runtime-build):" "$ROOT/.github/workflows/ci.yml"'

check "the harness reads MICOLD_E2E_ARGS_<suite> for a suite's extra libtest arguments" 'grep -q "MICOLD_E2E_ARGS_" "$ROOT/scripts/e2e/e2e-kind.sh"'

# The e2e images take prebuilt binaries, so only the Dockerfile's own compile stage sees .dockerignore. What keeps a
# pull request from breaking it unseen: it runs for the files below, and no crate reads a directory the context drops.
check "the cold image build runs when the manifests, lockfile, build scripts or cargo config change" \
  'grep -qF -- "packaging/orchestrator/Dockerfile packaging/orchestrator/mise.sha256 .dockerignore Cargo.lock '\'':(glob)**/Cargo.toml'\'' '\'':(glob)**/build.rs'\'' .cargo" "$ROOT/.github/workflows/ci.yml"'
ignored="$(grep -xE '[a-z]+' "$ROOT/.dockerignore" | paste -sd'|')"
reads="$(git -C "$ROOT" grep -nE "(include_str|include_bytes|include_dir)!\([^)]*\.\./($ignored)/|\"(\.\./)+($ignored)/" -- 'crates/*/src/*.rs' 'crates/*/build.rs' || true)"
check "no crate source or build script reads a dockerignored directory ($ignored)" '[ -n "$ignored" ] && [ -z "$reads" ]'
[ -z "$reads" ] || echo "$reads"

echo
if [ "$failures" -ne 0 ]; then
  echo "e2e-images: $failures of $cases case(s) failed"
  exit 1
fi
echo "e2e-images: all $cases cases passed"
