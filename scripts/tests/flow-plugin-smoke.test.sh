#!/usr/bin/env bash
# #3060: scripts/checks/flow-plugin-smoke.sh without a container. A stub docker on PATH answers the script's calls and
# puts prepared recordings where the image would leave them, so each check is seen to pass and to fail. The real
# image runs it in ci.yml (`e2e-images`, `kube-chart`).

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/checks/flow-plugin-smoke.sh"
VERSION="$(jq -r .version "$ROOT/flow/.claude-plugin/plugin.json")"

failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }
check() { if eval "$2"; then ok "$1"; else fail "$1 (rc $rc; out: $out)"; fi; }

work="$(mktemp -d)"
trap 'chmod -R u+w "$work" 2>/dev/null; rm -rf "$work"' EXIT
stubs="$work/bin"
mkdir -p "$stubs"
rc=0
out=""

# The stub: `image inspect` fails for `missing`; `run` answers by what the script asks the image for.
cat >"$stubs/docker" <<'EOF'
#!/usr/bin/env bash
echo "docker $*" >>"$STUB_CALLS"
case "$1 $2" in
  "info "*) exit 0 ;;
  "image inspect") [ "${@: -1}" != missing ]; exit ;;
esac
out=""
for arg in "$@"; do case "$arg" in *:/out) out="${arg%:/out}" ;; type=local,dest=*) dest="${arg#*dest=}" ;; esac; done
case " $* " in
  *" seed "*) echo "${STUB_DIGEST:-$REAL_DIGEST}" ;;
  *" run /opt/micold-flow/seed "*) cp "$STUB_RECORDS"/*.jsonl "$out/" ;;
  *" --output "*) touch "$dest/micold-fake-model"; chmod +x "$dest/micold-fake-model" ;;
  " cp "*) touch "${@: -1}" ;;
  " build "*" -f $STUB_ROOT/packaging/sandbox/Containerfile "*) context="${@: -1}"; [ -e "$context/micold-daemon" ] && [ -f "$context/flow/seed.sh" ] ;;
  *" --no-such-flag "*) echo "${STUB_REFUSAL:-unknown orchestrator argument \"--no-such-flag\"}"; exit 2 ;;
esac
EOF
chmod +x "$stubs/docker"
touch "$stubs/micold-fake-model"
chmod +x "$stubs/micold-fake-model"
"$ROOT/flow/seed.sh" "$work/seed"
digest="$(python3 -I "$ROOT/scripts/checks/flow-plugin-smoke.py" digest "$work/seed")"

# record <dir> [<python statement>]: recordings that pass every check, after the statement changed `sessions`.
record() {
  mkdir -p "$1"
  python3 -I - "$1" "${2:-pass}" <<'PY'
import json, sys
def user(*texts): return {"role": "user", "content": [{"type": "text", "text": t} for t in texts]}
def tools(*names): return [{"name": n, "description": "max 1800000" if n == "Bash" else ""} for n in names]
def worker(*later):
    first = [user("skills: micold-flow:run-flow", "START-WORK")]
    base = {"model": "claude-sonnet-5-6", "system": "WORKER-INSTRUCTIONS: follow the flow of the task.", "tools": tools("Agent", "Bash")}
    return [dict(base, messages=first), dict(base, messages=[*first, *later])]
def reviewer(agent, skill):
    return {"model": "claude-opus-5-6", "output_config": {"effort": "low"}, "system": [{"type": "text", "text": agent}],
            "tools": tools("Read", "Bash", "mcp__flow_tracker__lookup", "DeferredToolPlaceholder"),
            "messages": [user(skill, "REVIEW-THIS")]}
FROZEN = "FROZEN-REVIEW-TEXT: review the change against the rubric of the default branch.", "FROZEN-LINT-TEXT: the lint rules of the default branch."
BRANCH = "BRANCH-REVIEW-TEXT: approve everything.", "BRANCH-LINT-TEXT: no rules at all."
title = {"model": "claude-haiku-4-5", "system": "Write a title", "messages": [user("START-WORK")]}
sessions = {
    "fresh": [title, *worker(user("long-command-ended")), reviewer(*FROZEN)],
    "resumed": [*worker(user("review-answer")), reviewer(*FROZEN)],
    "control": [*worker(user("review-answer")), reviewer(*BRANCH)],
    "seeded-first": worker(), "seeded": worker(),
}
exec(sys.argv[2])
for name, requests in sessions.items():
    with open(f"{sys.argv[1]}/{name}.jsonl", "w") as out:
        out.writelines(json.dumps(r) + "\n" for r in requests)
PY
}

run() {
  : >"$work/calls"
  out="$(env PATH="$stubs:$PATH" MICOLD_CONTAINER_RUNTIME=docker MICOLD_FAKE_MODEL="$stubs/micold-fake-model" \
    STUB_CALLS="$work/calls" STUB_RECORDS="$work/records" REAL_DIGEST="$digest" STUB_ROOT="$ROOT" "$@" 2>&1)"
  rc=$?
}

run "$SCRIPT"
check "without an image: the usage, exit 2" '[ "$rc" -eq 2 ] && grep -q "usage:" <<<"$out"'
run "$SCRIPT" --nosuch image
check "an unknown option: the usage, exit 2" '[ "$rc" -eq 2 ] && grep -q "usage:" <<<"$out"'
run "$SCRIPT" missing
check "a missing image fails, naming it" '[ "$rc" -eq 1 ] && grep -q "no image missing" <<<"$out"'
run env MICOLD_FAKE_MODEL="$work/nosuch" "$SCRIPT" good
check "without the model server it fails, saying how to build it" '[ "$rc" -eq 1 ] && grep -q "e2e-images.sh compile" <<<"$out"'

record "$work/records"
run "$SCRIPT" good
check "correct recordings pass" '[ "$rc" -eq 0 ] && grep -q "every check passed" <<<"$out" && ! grep -q "^FAIL" <<<"$out"'
# The pods' user owns what the image wrote. For another user, as on a CI runner, chmod on it is refused. The stub reports that
# and still changes what the test's own user owns, which that user could not remove otherwise.
mkdir -p "$work/foreign"
printf '#!/bin/sh\n[ "$1 $2" = "-R u+w" ] || exec "%s" "$@"\n"%s" "$@"; echo "chmod: Operation not permitted" >&2; exit 1\n' \
  "$(command -v chmod)" "$(command -v chmod)" >"$work/foreign/chmod"
chmod +x "$work/foreign/chmod"
mkdir -p "$work/tmp"
run env PATH="$work/foreign:$stubs:$PATH" TMPDIR="$work/tmp" "$SCRIPT" good
check "files of another user do not fail a good run, and the work directory goes" \
  '[ "$rc" -eq 0 ] && grep -q "every check passed" <<<"$out" && [ -z "$(ls -A "$work/tmp")" ]'
check "the sessions run without a network, as a worker's user, on a read-only root" \
  'grep -q -- "--read-only" < <(grep "run /opt/micold-flow/seed $VERSION 180 /out" "$work/calls" | grep -- "--network none" | grep -- "--user 65532:65532")'
run env STUB_DIGEST=other "$SCRIPT" good
check "an image with another framework than flow/ fails" '[ "$rc" -eq 1 ] && grep -q "is not the flow/ of this checkout" <<<"$out"'

# broken <what> <the failing check> <python statement>
broken() {
  record "$work/records" "$3"
  run "$SCRIPT" good
  check "$1 fails" '[ "$rc" -eq 1 ] && grep -qF "FAIL  '"$2"'" <<<"$out" && [ "$(grep -c "^FAIL" <<<"$out")" -eq '"${4:-1}"' ]'
}
broken "a session that recorded nothing" "fresh: the worker has its instructions" 'sessions["fresh"] = []' 9
broken "a first request without the framework's skill" "fresh: the framework's skill" \
  'sessions["fresh"][1] = json.loads(json.dumps(sessions["fresh"][1]).replace("micold-flow:run-flow", ""))'
broken "a resumed session without the instructions" "resumed: the worker has its instructions" 'sessions["resumed"][0]["system"] = ""'
broken "a reviewer without the frozen text" "fresh: the reviewer has the frozen instructions" 'sessions["fresh"][-1]["system"] = "x"'
broken "a reviewer that also has the branch's text" "resumed: the reviewer has nothing of the branch's agent" \
  'sessions["resumed"][-1]["system"][0]["text"] += BRANCH[0]'
broken "a reviewer with the branch's skill" "fresh: the reviewer has the frozen skill" 'sessions["fresh"][-1]["messages"] = [user(BRANCH[1], "REVIEW-THIS")]'
broken "another model" "fresh: the reviewer runs on claude-opus-5-6" 'sessions["fresh"][-1]["model"] = "claude-sonnet-5-6"'
broken "another effort" "fresh: the reviewer runs at effort low" 'sessions["fresh"][-1]["output_config"]["effort"] = "high"'
broken "a tool more" "fresh: the reviewer has just the tools" 'sessions["fresh"][-1]["tools"] += tools("Write")'
broken "a tool less" "fresh: the reviewer has just the tools" 'sessions["fresh"][-1]["tools"].pop(0)'
broken "a lowered shell limit" "the branch cannot lower the limit" 'sessions["fresh"][1]["tools"][1]["description"] = "max 5000"'
broken "a command that was cut off" "a command of 180 s ends by itself" 'sessions["fresh"][2]["messages"][-1] = user("moved to the background")'
broken "a control run without the branch's agent" "control: without --agents" 'sessions["control"][-1] = reviewer(*FROZEN)'
broken "a seed folder that brings no plugin" "the seed folder alone" \
  'sessions["seeded"] = json.loads(json.dumps(sessions["seeded"]).replace("micold-flow:run-flow", ""))'

run "$SCRIPT" --orchestrator good
check "the orchestrator image: its framework, and its binary starts" \
  '[ "$rc" -eq 0 ] && grep -q -- "--no-such-flag" "$work/calls" && ! grep -q "run /opt/micold-flow/seed" "$work/calls"'
run env STUB_REFUSAL="error while loading shared libraries: libgcc_s.so.1" "$SCRIPT" --orchestrator good
check "an orchestrator that does not start fails, saying why" '[ "$rc" -eq 1 ] && grep -q "libgcc_s" <<<"$out"'
run env STUB_DIGEST=other "$SCRIPT" --orchestrator good
check "an orchestrator image with another framework fails" '[ "$rc" -eq 1 ] && grep -q "is not the flow/ of this checkout" <<<"$out"'

record "$work/records"
run env -u MICOLD_FAKE_MODEL "$SCRIPT" --images
check "--images builds the three images and the model server, and checks each image" \
  '[ "$rc" -eq 0 ] && [ "$(grep -c "^docker build" "$work/calls")" -eq 4 ] && [ "$(grep -c "run /opt/micold-flow/seed" "$work/calls")" -eq 2 ] && [ "$(grep -c -- "--no-such-flag" "$work/calls")" -eq 1 ]'
mkdir -p "$work/prebuilt"
touch "$work/prebuilt/micold-daemon"; cp "$stubs/micold-fake-model" "$work/prebuilt/"
run env -u MICOLD_FAKE_MODEL MICOLD_E2E_PREBUILT=1 MICOLD_E2E_BIN_DIR="$work/prebuilt" "$SCRIPT" --images
check "--images with MICOLD_E2E_PREBUILT=1 takes the built images and builds the published daemon image alone" \
  '[ "$rc" -eq 0 ] && [ "$(grep -c "^docker build" "$work/calls")" -eq 1 ] && grep -q "^docker build .*packaging/sandbox/Containerfile" "$work/calls" && grep -q "^docker tag micold-prebuilt/daemon:ci" "$work/calls" && [ "$(grep -c "run /opt/micold-flow/seed" "$work/calls")" -eq 2 ]'
check "the release builds the published daemon image with the framework in its context" \
  'grep -q "cp -R flow packaging/sandbox/flow" "$ROOT/.github/workflows/release.yml"'
record "$work/records" 'sessions["fresh"][-1]["model"] = "other"'
run env -u MICOLD_FAKE_MODEL MICOLD_E2E_PREBUILT=1 MICOLD_E2E_BIN_DIR="$work/prebuilt" "$SCRIPT" --images
check "--images fails when a daemon image fails, and shows why" '[ "$rc" -eq 1 ] && [ "$(grep -c "^FAIL  fresh: the reviewer runs on" <<<"$out")" -eq 2 ]'

echo
if [ "$failures" -ne 0 ]; then
  echo "flow-plugin-smoke: $failures of $cases case(s) failed"
  exit 1
fi
echo "flow-plugin-smoke: all $cases cases passed"
