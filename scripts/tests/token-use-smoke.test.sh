#!/usr/bin/env bash
# #3141: scripts/checks/token-use-smoke.sh without a container. A stub docker on PATH answers the script's calls and puts
# prepared recordings where the image would leave them, so each check is seen to pass and to fail. The real image runs
# it in ci.yml (`e2e-images`, `kube-chart`).

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/checks/token-use-smoke.sh"

failures=0
cases=0
ok() { cases=$((cases + 1)); printf 'ok    %s\n' "$1"; }
fail() { cases=$((cases + 1)); failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }
check() { if eval "$2"; then ok "$1"; else fail "$1 (rc $rc; out: $out)"; fi; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
stubs="$work/bin"
mkdir -p "$stubs"
rc=0
out=""

cat >"$stubs/docker" <<'EOS'
#!/usr/bin/env bash
echo "docker $*" >>"$STUB_CALLS"
case "$1 $2" in
  "info "*) exit 0 ;;
  "image inspect") [ "${@: -1}" != missing ]; exit ;;
esac
out=""
for arg in "$@"; do case "$arg" in *:/out) out="${arg%:/out}" ;; type=local,dest=*) dest="${arg#*dest=}" ;; esac; done
case " $* " in
  *" run /out "*) cp "$STUB_RECORDS"/* "$out/" ;;
  *" --output "*) mkdir -p "$dest"; touch "$dest/micold-fake-model"; chmod +x "$dest/micold-fake-model" ;;
esac
EOS
chmod +x "$stubs/docker"
touch "$stubs/micold-fake-model"
chmod +x "$stubs/micold-fake-model"

# record [<python statement>]: recordings that pass every check, after the statement changed `check`, `lines` or `subagents`.
record() {
  rm -rf "$work/records"
  mkdir -p "$work/records"
  python3 -I - "$work/records" "${1:-pass}" <<'PY'
import json, sys
figures = lambda total: {"total": total}
check = {"totals": {"input": 60, "write_5m": 1600, "write_1h": 0, "read": 2200, "output": 140},
         "parts": {"Instructions": figures(90), "Tool": figures(500)}}
def attached(**a): return {"type": "attachment", "attachment": a}
lines = [attached(type="prompt_snapshot", systemPrompt=["x", "TOKEN-USE-ROLE: you are the worker of this smoke check and follow its instructions."]),
         {"type": "user", "message": {"content": [{"type": "tool_result", "content": [{"type": "tool_reference", "tool_name": "WebFetch"}]}]}}]
subagents = ["agent-a1.jsonl"]
exec(sys.argv[2])
with open(f"{sys.argv[1]}/check.json", "w") as out: json.dump(check, out)
with open(f"{sys.argv[1]}/conversation.jsonl", "w") as out: out.writelines(json.dumps(l) + "\n" for l in lines)
with open(f"{sys.argv[1]}/subagents.txt", "w") as out: out.writelines(n + "\n" for n in subagents)
PY
}

run() {
  : >"$work/calls"
  out="$(env PATH="$stubs:$PATH" MICOLD_CONTAINER_RUNTIME=docker MICOLD_FAKE_MODEL="$stubs/micold-fake-model" \
    STUB_CALLS="$work/calls" STUB_RECORDS="$work/records" "$@" 2>&1)"
  rc=$?
}

run "$SCRIPT"
check "without an image: the usage, exit 2" '[ "$rc" -eq 2 ] && grep -q "usage:" <<<"$out"'
run "$SCRIPT" --nosuch
check "an option: the usage, exit 2" '[ "$rc" -eq 2 ] && grep -q "usage:" <<<"$out"'
run "$SCRIPT" missing
check "a missing image fails, naming it" '[ "$rc" -eq 1 ] && grep -q "no image missing" <<<"$out"'

record
run "$SCRIPT" good
check "correct recordings pass" '[ "$rc" -eq 0 ] && grep -q "every check passed" <<<"$out" && ! grep -q "^FAIL" <<<"$out"'
check "the session runs without a network, as a worker's user, on a read-only root" \
  'grep -q -- "--read-only" < <(grep "run /out" "$work/calls" | grep -- "--network none" | grep -- "--user 65532:65532")'
run env MICOLD_FAKE_MODEL="$work/nosuch" "$SCRIPT" good
check "without the model server at hand it is built" '[ "$rc" -eq 0 ] && grep -q "^docker build .*--target fake-model" "$work/calls"'

# broken <what> <the failing check> <python statement>
broken() {
  record "$3"
  run "$SCRIPT" good
  check "$1 fails" '[ "$rc" -eq 1 ] && grep -qF "FAIL  '"$2"'" <<<"$out" && [ "$(grep -c "^FAIL" <<<"$out")" -eq '"${4:-1}"' ]'
}
broken "a lost request" "the input tokens are the 60" 'check["totals"]["input"] = 43'
broken "a request counted twice" "the read tokens are the 2200" 'check["totals"]["read"] = 3400'
broken "written tokens that are missing" "the written tokens are the 1600" 'del check["totals"]["write_5m"]'
broken "no figures at all" "the output tokens are the 140" 'check = {}' 6
broken "a role prompt that is not in the transcript" "the role prompt" 'lines.pop(0)'
broken "a CLAUDE.md that is not found" "the CLAUDE.md" 'del check["parts"]["Instructions"]'
broken "no tools" "the tools have a part" 'del check["parts"]["Tool"]'
broken "no loaded tool" "a loaded tool" 'lines.pop()'
broken "no subagent file" "the subagent" 'subagents = []'

# The judge runs as another user than the image, and the CLI writes its transcript for its owner only.
touch "$work/private.jsonl"
chmod 0600 "$work/private.jsonl"
rc=0
out="$(python3 -I "$ROOT/scripts/checks/token-use-smoke.py" keep "$work/private.jsonl" "$work/kept.jsonl" 2>&1)" || rc=$?
check "the kept transcript is readable by anyone" '[ "$rc" = 0 ] && [ "$(stat -c %a "$work/kept.jsonl")" = 644 ]'

echo
if [ "$failures" -ne 0 ]; then
  echo "token-use-smoke: $failures of $cases case(s) failed"
  exit 1
fi
echo "token-use-smoke: all $cases cases passed"
