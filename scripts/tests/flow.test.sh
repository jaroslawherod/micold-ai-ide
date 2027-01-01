#!/usr/bin/env bash
# #3060: the flow framework's own tests (flow/tests, Python's standard library only). Python 3.12 and later
# exits non-zero when discovery finds no test; 3.11 does not, so the count is checked here.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
cd "$ROOT" || exit 1

export PYTHONDONTWRITEBYTECODE=1
out="$(python3 -m unittest discover -s flow/tests -t flow 2>&1)"
rc=$?
echo "$out"
if [ "$rc" -ne 0 ]; then
  echo "flow: the framework's tests failed"
  exit 1
fi
if ! grep -qE '^Ran [1-9][0-9]* tests? in ' <<<"$out"; then
  echo "flow: no test ran"
  exit 1
fi

# T030: the single file and the action, as another project uses them.

failures=0 rc=0
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
check() { # <name> <condition>
  if eval "$2"; then printf 'ok    %s\n' "$1"; else printf 'FAIL  %s (rc %s)\n%s\n' "$1" "$rc" "$out"; failures=$((failures + 1)); fi
}

scripts/flow/pack.sh "$work/one" >"$work/pack.out" 2>&1; rc=$?; out="$(cat "$work/pack.out")"
check "pack.sh writes the file" '[ "$rc" -eq 0 ] && [ -f "$work/one/micold-flow.pyz" ]'
# Another time, umask, folder and set of compiled files: none of them may show.
mkdir -p "$work/copy/scripts" && cp -R flow LICENSE "$work/copy/" && cp -R scripts/flow "$work/copy/scripts/"
find "$work/copy" -exec touch -d 2001-02-03 {} + && chmod -R go-rwx "$work/copy"
mkdir -p "$work/copy/flow/micold_flow/__pycache__" && : >"$work/copy/flow/micold_flow/__pycache__/cli.cpython-311.pyc"
(cd / && umask 077 && "$work/copy/scripts/flow/pack.sh" "$work/two") >/dev/null 2>&1; rc=$?
check "the same source gives the same bytes" '[ "$rc" -eq 0 ] && cmp "$work/one/micold-flow.pyz" "$work/two/micold-flow.pyz"'
out="$(python3 -m zipfile -l "$work/one/micold-flow.pyz" 2>&1)"
check "it holds the licence, the steps and the preset, and no test" \
  'grep -q "^LICENSE " <<<"$out" && grep -q "^steps/review/rubric.md " <<<"$out" && grep -q "^presets/light.toml " <<<"$out" && ! grep -qE "^tests/|__pycache__|seed.sh|action.yml" <<<"$out"'
out="$(scripts/flow/pack.sh 2>&1)"; rc=$?
check "pack.sh without a folder says how it is called" '[ "$rc" -eq 2 ] && grep -q "usage: pack.sh <dir>" <<<"$out"'

# Checkouts of another project: nothing of Micold is in them, and Python must not load what stands there.
mkdir -p "$work/bare/micold_flow" "$work/good/.micold/flow" "$work/wrong/.micold/flow"
echo 'raise SystemExit(7)' | tee "$work/bare/json.py" >"$work/bare/micold_flow/__init__.py"
printf 'framework = 1\npreset = "light"\n[actions.check]\nreplace = { run = "make test" }\n' >"$work/good/.micold/flow/flow.toml"
sed 's/actions.check/actions.chek/' "$work/good/.micold/flow/flow.toml" >"$work/wrong/.micold/flow/flow.toml"
MISTAKE='.micold/flow/flow.toml:3: unknown action "chek", did you mean "check"?'
cp "$work/one/micold-flow.pyz" "$work/file.pyz"

pyz() { out="$(cd "$1" && python3 "$work/file.pyz" "${@:2}" 2>&1)"; rc=$?; }
pyz "$work/bare" check
check "the file checks a bare checkout" '[ "$rc" -eq 0 ] && [ "$out" = "micold-flow: no mistake found" ]'
pyz "$work/good" show
check "it shows the preset with the project's step" '[ "$rc" -eq 0 ] && grep -q "make test  command  project" <<<"$out" && grep -q "review  review  preset" <<<"$out"'
pyz "$work/wrong" check
check "it names the mistake" '[ "$rc" -eq 1 ] && [ "$out" = "$MISTAKE" ]'
pyz "$work/good" copy review
check "it copies a default step" '[ "$rc" -eq 0 ] && cmp flow/steps/review/rubric.md "$work/good/.micold/flow/steps/review/rubric.md"'
rm -r "$work/good/.micold/flow/steps"

# The steps of the action, run as the runner does: `run` with bash, in the folder of the job, with the action's own folder in
# GITHUB_ACTION_PATH. Each `run` stands on one line, and the input reaches it through a variable only.
action="flow/action.yml"
mapfile -t steps < <(sed -n 's/^ *\(- \)\{0,1\}run: //p' "$action" 2>/dev/null)
out="$(cat "$action" 2>&1)"; rc=0
check "the action is composite, with a run of one line in bash, and takes root as a variable" \
  'grep -q "^  using: composite$" "$action" && [ "${#steps[@]}" -ge 1 ] && [ "$(grep -c "shell: bash$" "$action")" -eq "${#steps[@]}" ] && ! grep -q "uses:" < <(grep -v "^#" "$action") &&
   grep -qF "ROOT: \${{ inputs.root }}" "$action" && ! grep -qF "\${{" < <(grep "run:" "$action") && grep -qE "^    default: \"?\.\"?$" "$action"'
act() { # <folder of the job> <root> [folder with another python3]
  local step
  out="" rc=0
  for step in "${steps[@]}"; do
    printf '%s\n' "$step" >"$work/step.sh"
    out+="$(cd "$1" && PATH="${3:+$3:}$PATH" GITHUB_ACTION_PATH="$ROOT/flow" ROOT="$2" bash --noprofile --norc -eo pipefail "$work/step.sh" 2>&1)" || { rc=$?; return; }
  done
}
act "$work/good" .
check "the action passes on a correct project" '[ "${#steps[@]}" -ge 1 ] && [ "$rc" -eq 0 ] && [ "$out" = "micold-flow: no mistake found" ]'
act "$work/bare" .
check "it passes on a project without files, and loads nothing from it" '[ "${#steps[@]}" -ge 1 ] && [ "$rc" -eq 0 ]'
act "$work/wrong" .
check "it fails on a wrong one with the text of the check" '[ "$rc" -eq 1 ] && [ "$out" = "$MISTAKE" ]'
act "$work" wrong
check "it takes root" '[ "$rc" -eq 1 ] && [ "$out" = "$MISTAKE" ]'

# An older Python: this one, told that it is 3.10. That an older one can read the first two files is checked by their syntax.
mkdir "$work/old"
cat >"$work/old/python3" <<SH
#!/usr/bin/env bash
[ "\$1" = -I ] && shift
exec "$(command -v python3)" -c 'import runpy, sys
sys.version_info = (3, 10, 1, "final", 0)
sys.argv = sys.argv[1:]
runpy.run_path(sys.argv[0], run_name="__main__")' "\$@"
SH
chmod +x "$work/old/python3"
OLD='micold-flow needs Python 3.11 or later, this is 3.10'
out="$(cd "$work/good" && "$work/old/python3" "$work/file.pyz" check 2>&1)"; rc=$?
check "the file says which Python it needs" '[ "$rc" -eq 2 ] && [ "$out" = "$OLD" ]'
act "$work/good" . "$work/old"
check "so does the action" '[ "$rc" -eq 2 ] && [ "$out" = "$OLD" ]'
out="$(python3 - "$work/file.pyz" flow/bin/micold-flow 2>&1 <<'PY'
import ast, sys, zipfile

with zipfile.ZipFile(sys.argv[1]) as file:
    texts = [file.read(name) for name in ["__main__.py", "micold_flow/__init__.py", "micold_flow/__main__.py"]]
for text in [*texts, open(sys.argv[2], "rb").read()]:
    ast.parse(text, feature_version=(3, 4))
PY
)"; rc=$?
check "an older Python can read what says it" '[ "$rc" -eq 0 ]'

[ "$failures" -eq 0 ] || { echo "flow: $failures checks failed"; exit 1; }
echo "flow: passed"
