#!/usr/bin/env bash
# scripts/checks/check-ci-paths.py (#2913): a path pattern CI decides with that matches no tracked file
# is named, in every source the check reads; a source it cannot read is an error of its own (exit 2);
# and this repository's own patterns all match.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/checks/check-ci-paths.py"
MAP=scripts/ci/ci-e2e-map.txt
GUARDRAILS=scripts/ci/guardrails-scope.conf
PLAN=scripts/ci/ci-plan.sh
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0
ok() { printf 'ok    %s\n' "$1"; }
fail() { failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }

fx="$work/repo"
mkdir -p "$fx"/{scripts/ci,scripts/tests,crates/a/src/deep,deploy/kind,.github/workflows,.claude,site/checks}
git -C "$fx" init -q
printf '/out/\nsite/book/\n' >"$fx/.gitignore"
touch "$fx/crates/a/src/lib.rs" "$fx/crates/a/src/deep/x.rs" "$fx/deploy/kind/e2e.yaml" "$fx/Dockerfile.web" \
  "$fx/site/checks/package.json" "$fx/scripts/tests/a.test.sh" "$fx/Cargo.toml"
printf '# a comment|x\ncrates/a/*|core\nDockerfile.web|local\n' >"$fx/$MAP"
printf '# c\n[settings]\nthreshold = 80\n\n[rust]\ncrates/*/src/**\n' >"$fx/$GUARDRAILS"
cat >"$fx/$PLAN" <<'P'
case "$p" in .github/workflows/* | scripts/tests/*.test.sh) x ;; esac
  case "$p" in
    deploy/kind/* | Cargo.toml)
      # crates/comment/*) is prose
      y ;;
    "$dir"/*) z ;;
  esac
P
printf '* text=auto\n/Cargo.toml a\ndeploy/** b\n*.sh c\n' >"$fx/.gitattributes"
cat >"$fx/.github/workflows/ci.yml" <<'P'
on: # scripts/in-a-comment.sh
  pull_request:
    paths:
      - crates/a/**
jobs:
  a:
    steps:
      - run: scripts/tests/a.test.sh && ls site/book && docker build -f Dockerfile.web -t ghcr.io/o/packages/x .
      - key: ${{ hashFiles('deploy/kind/e2e.yaml') }}
P
printf '[tasks.a]\ndescription = "reads deploy/old/prose.yaml"\nrun = "{{config_root}}/scripts/tests/a.test.sh"\n' >"$fx/mise.toml"
printf '{"command": "$CLAUDE_PROJECT_DIR/scripts/tests/a.test.sh"}\n' >"$fx/.claude/settings.json"
printf 'updates:\n  - package-ecosystem: cargo\n    directory: /\n  - package-ecosystem: npm\n    directory: /site/checks\n' >"$fx/.github/dependabot.yml"
printf '{"packages": {".": {"extra-files": [{"type": "toml", "path": "Cargo.toml"}]}}}\n' >"$fx/release-please-config.json"
git -C "$fx" add -A
git -C "$fx" -c user.name=t -c user.email=t@example.invalid commit -qm fixture

run() { "$SCRIPT" "$fx" >"$work/out" 2>"$work/err"; }

run; rc=$?
if [ "$rc" = 0 ]; then ok "a tree whose patterns all match passes"; else fail "clean fixture (exit $rc): $(cat "$work/out" "$work/err")"; fi

# stale <description> <file> <pattern> <sed expression that puts it there>
stale() {
  sed -i "$4" "$fx/$2"
  run; rc=$?
  if [ "$rc" = 1 ] && grep -qE "^$2:[0-9]+: " "$work/out" && grep -qF -- ": $3" "$work/out" && [ "$(wc -l <"$work/out")" = 1 ]; then
    ok "$1"
  else fail "$1 (exit $rc): $(cat "$work/out" "$work/err")"; fi
  git -C "$fx" checkout -q -- .
}
stale "the e2e map" "$MAP" 'deploy/e2e/*' '$a deploy/e2e/*|core'
stale "the e2e map: a leading slash never matches" "$MAP" '/Dockerfile.web' 's|^Dockerfile|/Dockerfile|'
stale "a case arm of a CI script" "$PLAN" 'scripts/gone/*.sh' 's#scripts/tests/\*.test.sh)#scripts/tests/*.test.sh | scripts/gone/*.sh)#'
stale "a case arm on its own line" "$PLAN" 'deploy/old/*' 's#deploy/kind/\*#deploy/old/*#'
stale ".gitattributes" .gitattributes '/Dockerfile.old' '$a /Dockerfile.old a'
stale "guardrails-scope.conf" "$GUARDRAILS" 'crates/*/lib/**' '$a crates/*/lib/**'
stale "guardrails-scope.conf: * stays in one directory" "$GUARDRAILS" 'crates/*.rs' '$a crates/*.rs'
stale "a workflow's paths filter" .github/workflows/ci.yml 'crates/b/**' 's|crates/a/|crates/b/|'
stale "a workflow's command" .github/workflows/ci.yml 'scripts/a.sh' 's|scripts/tests/a.test.sh|scripts/a.sh|'
stale "a workflow's Dockerfile" .github/workflows/ci.yml 'Dockerfile.gone' 's|Dockerfile.web|Dockerfile.gone|'
stale "a workflow's hashFiles" .github/workflows/ci.yml 'deploy/kind/gone.yaml' 's|e2e.yaml|gone.yaml|'
stale "a mise task's command" mise.toml 'scripts/a.sh' 's|scripts/tests/a.test.sh|scripts/a.sh|'
stale "an agent hook" .claude/settings.json 'scripts/a.sh' 's|scripts/tests/a.test.sh|scripts/a.sh|'
stale "a dependabot directory" .github/dependabot.yml '/site/gone' 's|/site/checks|/site/gone|'
stale "a release-please extra file" release-please-config.json 'Cargo.gone' 's|Cargo.toml|Cargo.gone|'

# A reader that finds nothing to read is an error, not a pass.
unreadable() {
  run; rc=$?
  if [ "$rc" = 2 ] && grep -qF -- "$2" "$work/err"; then ok "$1"; else fail "$1 (exit $rc): $(cat "$work/err")"; fi
  git -C "$fx" checkout -q -- .
}
rm "$fx/$MAP"; unreadable "a missing map is an error" "$MAP is missing"
echo '# empty' >"$fx/$GUARDRAILS"; unreadable "a source without a pattern is an error" "$GUARDRAILS gave no pattern"

if out="$("$SCRIPT" "$ROOT" 2>&1)"; then ok "this repository's patterns all match"; else fail "this repository: $out"; fi

echo
[ "$failures" -eq 0 ] || { echo "check-ci-paths: $failures case(s) failed"; exit 1; }
echo "check-ci-paths: all cases passed"
