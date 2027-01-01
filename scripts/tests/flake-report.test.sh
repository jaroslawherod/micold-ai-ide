#!/usr/bin/env bash
# Drives scripts/ci/flake-report.sh (#2742): one issue per flaky test. A stand-in `gh` holds the
# issues in a directory, so what is checked is the dedupe and what gets written, not GitHub.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/ci/flake-report.sh"
failures=0
pass() { printf 'ok    %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; [ $# -gt 1 ] && printf '%s\n' "$2" | sed 's/^/      /'; failures=$((failures + 1)); }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
cat >"$work/bin/gh" <<'STANDIN'
#!/usr/bin/env bash
# issues: $GH_DIR/<n>.json {number,state,title,body,comments:[{body}]}
echo "gh $*" >>"$GH_DIR/calls"
opt() { local want=$1; shift; while [ $# -gt 0 ]; do [ "$1" = "$want" ] && { printf '%s' "$2"; return; }; shift; done; }
case "$1 $2" in
  "issue list") [ -z "${GH_NOLIST:-}" ] || exit 1
    cat "$GH_DIR"/*.json 2>/dev/null | jq -s 'map(select(.state == "OPEN") | {number, title, body})' ;;
  "issue view") cat "$GH_DIR/$3.json" 2>/dev/null || exit 1 ;;
  "issue comment") body="$(cat "$(opt --body-file "$@")")"
    jq --arg b "$body" '.comments += [{body: $b}]' "$GH_DIR/$3.json" >"$GH_DIR/t" && mv "$GH_DIR/t" "$GH_DIR/$3.json" ;;
  "issue create") jq -n --arg t "$(opt --title "$@")" --rawfile b "$(opt --body-file "$@")" --arg l "$(opt --label "$@")" \
      '{number: 900, state: "OPEN", title: $t, body: $b, labels: $l, comments: []}' >"$GH_DIR/900.json"
    echo "https://github.com/o/r/issues/900" ;;
  "label create") ;;
  *) exit 1 ;;
esac
STANDIN
chmod +x "$work/bin/gh"

# issue <n> <state> <title> [body]
issue() { jq -n --argjson n "$1" --arg s "$2" --arg t "$3" --arg b "${4:-}" \
  '{number: $n, state: $s, title: $t, body: $b, comments: []}' >"$work/gh/$1.json"; }
reset() {
  rm -rf "$work/gh"; mkdir -p "$work/gh"
  printf 'flakes:\n  - id: kind-load\n    issue: https://github.com/o/r/issues/10\n    signature: %s\n  - id: other\n    issue: https://github.com/o/r/issues/11\n    signature: %s\n' \
    "'boom'" "'bang'" >"$work/flakes.yaml"
  cp "$work/flakes.yaml" "$work/flakes.orig"
}
printf 'setup\n\033[31mFAIL [ 1.0s] crate mod::waits_for_bind\033[0m\npanicked at src/x.rs:1\n' >"$work/run.log"
# report [args...]: sets $out, $code.
report() {
  out="$(CI_FLAKES="$work/flakes.yaml" GH_DIR="$work/gh" PATH="$work/bin:$PATH" \
    "$S" --test waits_for_bind --job "test (linux)" --run-url "${URL:-https://github.com/o/r/actions/runs/5}" --log "$work/run.log" "$@" 2>&1)"
  code=$?
}
says() { if [ "$code" = 0 ] && grep -qxF "$2" <<<"$out"; then pass "$1"; else fail "$1: exit $code, want '$2'" "$out"; fi; }
holds() { if jq -e "$3" "$work/gh/$2.json" >/dev/null 2>&1; then pass "$1"; else fail "$1" "$(cat "$work/gh/$2.json" 2>/dev/null)"; fi; }
no_call() { if grep -q "$2" "$work/gh/calls"; then fail "$1" "$(cat "$work/gh/calls")"; else pass "$1"; fi; }

reset; report
says "no open issue: files one" "FLAKE_ISSUE #900 new"
holds "labels: chore, flow:chore, area:flaky-test" 900 '.labels == "chore,flow:chore,area:flaky-test"'
holds "title names the test" 900 '.title | contains("waits_for_bind")'
holds "body has test, job, run URL and log excerpt without colour codes" 900 \
  '.body | contains("waits_for_bind") and contains("test (linux)") and contains("actions/runs/5") and contains("panicked at src/x.rs:1") and (contains("\u001b") | not)'
holds "body is an outcome issue" 900 '.body | contains("## Goal") and contains("## Scope") and contains("## Acceptance") and contains("## Depends")'

URL=https://github.com/o/r/actions/runs/6 report
says "the same test again: a comment" "FLAKE_ISSUE #900 commented"
holds "the comment names the new run" 900 '.comments | length == 1 and (.[0].body | contains("actions/runs/6"))'
URL=https://github.com/o/r/actions/runs/6 report
says "the same run again: nothing to add" "FLAKE_ISSUE #900 known"
report
says "the run the issue was filed for: nothing to add" "FLAKE_ISSUE #900 known"
holds "still one comment" 900 '.comments | length == 1'

reset; issue 42 OPEN "waits_for_bind times out on CI"; report
says "a hand-filed open issue naming the test gets the comment" "FLAKE_ISSUE #42 commented"
no_call "and no second issue" "issue create"

reset; issue 42 OPEN "waits_for_bind_twice times out"; report
says "an issue for a longer test name is another test" "FLAKE_ISSUE #900 new"

reset; issue 42 CLOSED "waits_for_bind times out"; report
says "a closed issue does not dedupe" "FLAKE_ISSUE #900 new"

reset; report --bugfix
holds "--bugfix: bug, flow:bugfix" 900 '.labels == "bug,flow:bugfix,area:flaky-test"'

reset; issue 10 OPEN "the kind load flake"; report --flake kind-load
says "a known flake comments on its entry's open issue" "FLAKE_ISSUE #10 commented"
if cmp -s "$work/flakes.yaml" "$work/flakes.orig"; then pass "flakes.yaml untouched"; else fail "flakes.yaml untouched" "$(cat "$work/flakes.yaml")"; fi

reset; issue 10 CLOSED "the kind load flake"; report --flake kind-load
says "an entry whose issue is closed: a new issue" "FLAKE_ISSUE #900 new"
if [ "$(diff "$work/flakes.orig" "$work/flakes.yaml" | grep '^>')" = ">     issue: https://github.com/o/r/issues/900" ]; then
  pass "only that entry now links the new issue"; else fail "only that entry now links the new issue" "$(cat "$work/flakes.yaml")"; fi

reset; GH_NOLIST=1 report
if [ "$code" = 2 ]; then pass "unreadable issue list: exit 2"; else fail "unreadable issue list: exit $code" "$out"; fi
no_call "and nothing is created" "issue create"

reset; report --flake nope
if [ "$code" = 2 ]; then pass "unknown flake id: exit 2"; else fail "unknown flake id: exit $code" "$out"; fi

[ "$failures" -eq 0 ] || { printf '%s failure(s)\n' "$failures"; exit 1; }
echo "all passed"
