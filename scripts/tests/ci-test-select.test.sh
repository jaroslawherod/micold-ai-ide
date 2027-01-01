#!/usr/bin/env bash
# Drives the test-target and module narrowing of the build plan (#3472: scripts/ci/ci-plan.sh with
# scripts/ci/ci-test-select.py) over crafted diffs in throwaway repositories. `cargo metadata` is a fixture;
# nothing is compiled.
#
# The invariant: a crate is narrowed only when the change can be followed to the modules that see it. Every
# doubt leaves the crate whole (no `.rust.tests` entry).
set -uo pipefail
unset EVENT GITHUB_EVENT_NAME
ROOT="$(git rev-parse --show-toplevel)"
PLAN="$ROOT/scripts/ci/ci-plan.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0
cases=0

cat >"$work/metadata.json" <<'JSON'
{"workspace_root":"/ws","packages":[
 {"name":"app","manifest_path":"/ws/crates/app/Cargo.toml","dependencies":[],"targets":[
   {"kind":["lib"],"name":"app","src_path":"/ws/crates/app/src/lib.rs"},
   {"kind":["test"],"name":"suite","src_path":"/ws/crates/app/tests/suite/main.rs"},
   {"kind":["test"],"name":"solo","src_path":"/ws/crates/app/tests/solo.rs"}]}]}
JSON

# put <repo> <path> <line>...: write a file.
put() { local d="$1" p="$2"; shift 2; mkdir -p "$d/$(dirname "$p")"; printf '%s\n' "$@" >"$d/$p"; }

# A crate with a multi-module target `suite` and a single-file target `solo`.
seed() {
  local d t
  d="$(mktemp -d -p "$work")"
  git -C "$d" init -q
  git -C "$d" config user.email t@example.com
  git -C "$d" config user.name t
  git -C "$d" config commit.gpgsign false
  cp "$ROOT/.gitattributes" "$d/.gitattributes"
  t=crates/app/tests
  put "$d" crates/app/src/lib.rs 'pub fn f() {}'
  put "$d" $t/suite/main.rs 'mod support;' 'mod queue;' 'mod board;' 'mod pods;'
  put "$d" $t/suite/support.rs 'pub fn s() {}'
  put "$d" $t/suite/queue.rs 'use crate::support;' 'pub fn helper() {}'
  put "$d" $t/suite/board.rs 'fn b() { crate::queue::helper(); }'
  put "$d" $t/suite/pods.rs 'mod hold;' 'mod away;'
  put "$d" $t/suite/pods/hold.rs 'pub fn h() {}'
  put "$d" $t/suite/pods/away.rs 'use super::hold;'
  put "$d" $t/solo.rs 'fn t() {}'
  git -C "$d" add -A
  git -C "$d" commit -qm seed
  echo "$d"
}

# check <name> <jq-expression> <repo>: commit what the caller changed and check the plan.
check() {
  local name="$1" expr="$2" d="$3" out
  git -C "$d" add -A
  git -C "$d" commit -qm change
  out="$(cd "$d" && CI_PLAN_METADATA="$work/metadata.json" "$PLAN" HEAD~1 HEAD 2>/dev/null)"
  cases=$((cases + 1))
  if jq -e "$expr" <<<"$out" >/dev/null 2>&1; then printf 'ok   %s\n' "$name"
  else failures=$((failures + 1)); printf 'FAIL %s: %s\n%s\n' "$name" "$expr" "$out"; fi
}
# again <repo>: commit the seed changes a case needs first.
again() { git -C "$1" add -A; git -C "$1" commit -qm seed2; }
add() { printf '%s\n' "$2" >>"$1"; }

whole='.rust.crates == ["app"] and (.rust.tests // {} | has("app") | not)'
sel() { echo ".rust.tests.app == $1"; }
T=crates/app/tests

d="$(seed)"; add "$d/$T/solo.rs" 'fn u() {}'
check "a single-file target alone" "$(sel '[{"target":"solo","modules":null}]')" "$d"
d="$(seed)"; add "$d/$T/suite/board.rs" 'fn c() {}'
check "a module nobody names: that module" "$(sel '[{"target":"suite","modules":["board"]}]')" "$d"
d="$(seed)"; add "$d/$T/suite/queue.rs" 'fn c() {}'
check "a module another names: both" "$(sel '[{"target":"suite","modules":["board","queue"]}]')" "$d"
d="$(seed)"; add "$d/$T/suite/pods/hold.rs" 'fn c() {}'
check "a nested module a sibling imports" "$(sel '[{"target":"suite","modules":["pods::away","pods::hold"]}]')" "$d"
d="$(seed)"; add "$d/$T/suite/support.rs" 'fn c() {}'
check "a helper: the modules that use it" "$(sel '[{"target":"suite","modules":["board","queue","support"]}]')" "$d"
d="$(seed)"; add "$d/$T/suite/main.rs" 'fn root_helper() {}'
check "the root of a target: the whole target" "$(sel '[{"target":"suite","modules":null}]')" "$d"
d="$(seed)"; put "$d" $T/suite/fresh.rs 'fn t() {}'; add "$d/$T/suite/main.rs" 'mod fresh;'
check "a new module and its mod line: that module" "$(sel '[{"target":"suite","modules":["fresh"]}]')" "$d"
d="$(seed)"; put "$d" $T/suite/main.rs 'mod support;' 'mod queue;' 'mod board;' 'mod pods;' 'use board::x;'; again "$d"; add "$d/$T/suite/board.rs" 'fn c() {}'
check "a module the root names: the whole target" "$(sel '[{"target":"suite","modules":null}]')" "$d"
d="$(seed)"; add "$d/$T/suite/board.rs" 'macro_rules! m { () => {} }'
check "a macro: the whole target" "$(sel '[{"target":"suite","modules":null}]')" "$d"
d="$(seed)"; add "$d/$T/suite/board.rs" 'impl Display for Foreign {}'
check "an impl for a type of elsewhere: the whole target" "$(sel '[{"target":"suite","modules":null}]')" "$d"
d="$(seed)"; add "$d/$T/suite/board.rs" 'struct Local;'; add "$d/$T/suite/board.rs" 'impl Display for Local {}'
check "an impl for a local type stays a module change" "$(sel '[{"target":"suite","modules":["board"]}]')" "$d"
d="$(seed)"; put "$d" $T/suite/board.rs 'use super::*;' 'fn b() { queue::helper(); }'; again "$d"; add "$d/$T/suite/queue.rs" 'fn c() {}'
check "a glob import and a bare path are followed" "$(sel '[{"target":"suite","modules":["board","queue"]}]')" "$d"
d="$(seed)"; put "$d" $T/suite/board.rs 'use crate::{' '    queue::helper,' '    support,' '};'; again "$d"; add "$d/$T/suite/queue.rs" 'fn c() {}'
check "a multi-line use group is followed" "$(sel '[{"target":"suite","modules":["board","queue"]}]')" "$d"
d="$(seed)"; add "$d/$T/suite/board.rs" 'const Q: &str = include_str!("queue.rs");'; again "$d"; add "$d/$T/suite/queue.rs" 'fn c() {}'
check "a module another reads as text" "$(sel '[{"target":"suite","modules":["board","queue"]}]')" "$d"
d="$(seed)"; put "$d" $T/solo.rs 'fn t() { let d = env!("CARGO_MANIFEST_DIR"); read_dir(d); }'; again "$d"; add "$d/$T/suite/board.rs" 'fn c() {}'
check "a test that walks the crate's files runs too" "$(sel '[{"target":"solo","modules":null},{"target":"suite","modules":["board"]}]')" "$d"

d="$(seed)"; put "$d" $T/solo.rs '//! ci-reads: no test files' 'fn t() { let d = env!("CARGO_MANIFEST_DIR"); read_dir(d); }'; again "$d"; add "$d/$T/suite/board.rs" 'fn c() {}'
check "one that declares it reads no test files does not" "$(sel '[{"target":"suite","modules":["board"]}]')" "$d"

# Doubts: the crate stays whole.
d="$(seed)"; put "$d" $T/fixtures/a.json '{}'
check "a fixture: the whole crate" "$whole" "$d"
d="$(seed)"; put "$d" $T/orphan.rs 'fn t() {}'
check "a file no target compiles: the whole crate" "$whole" "$d"
d="$(seed)"; add "$d/crates/app/src/lib.rs" 'fn g() {}'
check "a source: the whole crate" "$whole" "$d"
d="$(seed)"; add "$d/crates/app/src/lib.rs" 'fn g() {}'; add "$d/$T/solo.rs" 'fn u() {}'
check "a source and a test: the whole crate" "$whole" "$d"
d="$(seed)"; add "$d/crates/app/src/lib.rs" 'const P: &str = "solo.rs";'; again "$d"; add "$d/$T/solo.rs" 'fn u() {}'
check "a test file the crate's source names: the whole crate" "$whole" "$d"
d="$(seed)"; put "$d" $T/suite/board.rs 'mod inner {' '    mod deeper;' '}'; again "$d"; add "$d/$T/suite/queue.rs" 'fn c() {}'
check "a module tree the plan cannot read: the whole crate" "$whole" "$d"
d="$(seed)"; rm "$d/$T/suite/pods/away.rs"; put "$d" $T/suite/pods.rs 'mod hold;'
check "a deleted module: nothing to follow, its parent runs" "$(sel '[{"target":"suite","modules":["pods"]}]')" "$d"

if [ "$failures" -gt 0 ]; then echo "$failures of $cases cases failed"; exit 1; fi
echo "all $cases cases passed"
