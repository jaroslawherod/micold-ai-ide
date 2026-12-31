#!/usr/bin/env bash
# This repository's own flow (#3062 FR-016, FR-021): `micold-flow check` of the same commit finds no mistake
# in it, and each command step ends as a step must (0 passed, 1 did not pass, 2 could not run), whatever the
# script behind it does. Every script and `gh` are stand-ins; no case builds or touches GitHub.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# The flow under test: `.micold/flow/` once this repository states the preset, until then the fixture.
OWN="$ROOT/scripts/tests/fixtures/micold-flow"
FLOW="$ROOT/flow/bin/micold-flow"
export PYTHONDONTWRITEBYTECODE=1
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
failures=0

# A project with that flow, the skills this repository has, and a stand-in for each script a step calls.
P="$tmp/project"
mkdir -p "$P/.micold" "$P/.claude/skills" "$P/scripts/autopilot" "$P/scripts/checks" "$P/scripts/ci" "$tmp/bin"
cp -r "$OWN" "$P/.micold/flow"
cp -r "$ROOT"/.claude/skills/speckit-* "$P/.claude/skills/"
stand_in() { # <script> : it ends as $END says: a number, or `signal`
  cat >"$P/$1" <<'S'
#!/usr/bin/env bash
echo "stand-in of $0 $*"
[ "$END" = signal ] && kill -TERM $$
exit "$END"
S
  chmod +x "$P/$1"
}
stand_in scripts/autopilot/scoped-gate.sh
stand_in scripts/checks/check-doc-set-complete.sh
cat >"$P/scripts/ci/ci-triage.sh" <<'S'
#!/usr/bin/env bash
[ -z "${VERDICT:-}" ] || printf '{"pr":%s,"overall": "%s","jobs":[]}\n' "$1" "$VERDICT"
[ "$END" = signal ] && kill -TERM $$
exit "$END"
S
chmod +x "$P/scripts/ci/ci-triage.sh"
cat >"$tmp/bin/gh" <<'S'
#!/usr/bin/env bash
# `gh api repos/{owner}/{repo}/pulls?state=open&head={owner}:<branch> -q ...`
[ "$1 $2" = "api repos/{owner}/{repo}/pulls?state=open&head={owner}:work" ] && { [ -z "${PR:-}" ] || echo "$PR"; exit 0; }
echo "gh: unexpected call: $*" >&2
exit 1
S
chmod +x "$tmp/bin/gh"
export PATH="$tmp/bin:$PATH"
g() { git -C "$P" -c user.email=t@t -c user.name=t "$@"; }
g init -q -b work; g add -A; g commit -qm base; g update-ref refs/remotes/origin/main HEAD

# step <name> <want-exit> <want-regex> [VAR=value...]: run the step's line as the framework does.
step() {
  local name="$1" want="$2" re="$3"; shift 3
  local line out code
  line="$(sed -n "s/^run = '\(.*\)'$/\1/p" "$P/.micold/flow/steps/$name/step.toml")"
  out="$(cd "$P" && env "$@" MICOLD_FLOW_STEP="$P/.micold/flow/steps/$name" bash -c "$line" 2>&1)"; code=$?
  if [ -n "$line" ] && [ "$code" = "$want" ] && grep -qE -- "$re" <<<"$out"; then echo "ok   $name with $* ends with $want"
  else failures=$((failures + 1)); echo "FAIL $name with $*: exit $code (want $want), output:"; sed 's/^/    /' <<<"$out"; fi
}

for one in 0:0 1:1 2:1 101:1 127:2 signal:2; do
  step scoped-gate "${one#*:}" 'stand-in of' "END=${one%:*}"
done
step docs-check 0 'stand-in of .* origin/main HEAD' END=0
for one in 1 2 101 127; do step docs-check "$one" 'stand-in of' "END=$one"; done
step docs-check 143 'stand-in of' END=signal # 0 and 1 are the only ends a flow goes on from

for one in NONE:0 INFRA:0 KNOWN_FLAKE:0 CODE:1; do
  step ci-triage 0 "\"overall\": \"${one%:*}\"" PR=7 "VERDICT=${one%:*}" "END=${one#*:}"
done
step ci-triage 2 '' PR=7 VERDICT= END=2
step ci-triage 2 '' PR=7 VERDICT=BOGUS END=0
step ci-triage 2 'no open pull request of work' PR= VERDICT=CODE END=1
for one in 101 127 signal; do step ci-triage 2 '' PR=7 VERDICT= "END=$one"; done

g update-ref -d refs/remotes/origin/main
step scoped-gate 2 'no merge base' END=0
# The real completeness check: without a merge base it is the script that says it cannot run.
cp "$ROOT/scripts/checks/check-doc-set-complete.sh" "$P/scripts/checks/"
step docs-check 2 'base ref unavailable|no merge base' END=0

checked() { # <name> <want-exit> <want-regex> <arg...>
  local name="$1" want="$2" re="$3"; shift 3
  local out code
  out="$("$FLOW" "$@" --root "$P" 2>&1)"; code=$?
  if [ "$code" = "$want" ] && grep -qE -- "$re" <<<"$out"; then echo "ok   $name"
  else failures=$((failures + 1)); echo "FAIL $name: exit $code (want $want), output:"; sed 's/^/    /' <<<"$out"; fi
}
checked "the check of this commit finds no mistake" 0 'no mistake found' check
checked "the flow bug shows the own steps with their layer" 0 'visual-review +review +project' show --flow bug
checked "an epic has title rules only with a plan in a file" 0 'title-rules +prompt +project +when label plan:file' show --flow plan
printf '\n[actions.review-plan]\nbefore = [{ step = "no-such-step" }]\n' >>"$P/.micold/flow/flow.toml"
checked "a mistake in the flow is named with its file and line" 1 '\.micold/flow/flow\.toml:[0-9]+: .*no-such-step' check

[ "$failures" -eq 0 ] || exit 1
