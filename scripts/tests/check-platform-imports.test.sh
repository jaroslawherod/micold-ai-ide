#!/usr/bin/env bash
# scripts/checks/check-platform-imports.py (#3000): the repository passes; a newly added import of a
# product domain from platform code fails, however it is written; imports from elsewhere pass.

set -uo pipefail

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SCRIPT="$ROOT/scripts/checks/check-platform-imports.py"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0
ok() { printf 'ok    %s\n' "$1"; }
fail() { failures=$((failures + 1)); printf 'FAIL  %s\n' "$1"; }

fx="$work/repo"
platform="$fx/crates/a/src/platform"
mkdir -p "$platform" "$fx/crates/a/src/sessions" "$fx/scripts/checks"
printf 'use crate::sessions::Old;\nuse crate::platform::store;\n' >"$platform/one.rs"
printf 'use crate::sessions::Session;\n' >"$platform/runtime.rs"
printf 'use crate::fleet::Daemon;\n' >"$fx/crates/a/src/sessions/mod.rs"
CHECK_ROOT="$fx" "$SCRIPT" --update
cp "$platform/one.rs" "$work/one.rs"

run() { CHECK_ROOT="$fx" "$SCRIPT" >"$work/out" 2>&1; }
# <line appended to one.rs> <the path reported> <label>
refused() {
  cp "$work/one.rs" "$platform/one.rs"
  printf '%b\n' "$1" >>"$platform/one.rs"
  run; local rc=$?
  if [ "$rc" = 1 ] && grep -qF -- "one.rs: new import of a product domain from platform code: $2" "$work/out"; then
    ok "$3"
  else
    fail "$3 (rc=$rc: $(cat "$work/out"))"
  fi
}
passes() { # <label>
  run; local rc=$?
  [ "$rc" = 0 ] && ok "$1" || fail "$1 (rc=$rc: $(cat "$work/out"))"
}

passes "the baseline passes; runtime.rs and a domain's own imports are not platform imports"
refused 'use crate::fleet::hub::Hub;' 'crate::fleet::hub' "a plain use is refused"
refused 'use crate::{\n    platform::config,\n    trackers::{self, tokens::Service as S},\n};' \
  'crate::trackers::tokens' "a name in a use group is refused"
refused 'fn f() { micold_core::review::diff(); }' 'micold_core::review::diff' "a path written inline is refused"
refused 'use crate::sessions::New;' 'crate::sessions::New' "another item of an already imported domain is refused"

cp "$work/one.rs" "$platform/one.rs"
printf '// use crate::fleet::Daemon;\nfn g() { crate::sessions::Old; }\n' >>"$platform/one.rs"
passes "a comment and a second use of a known import are not new"

: >"$platform/one.rs"
passes "a removed import passes"
grep -q -- "--update" "$work/out" && ok "a removed import is pointed out" || fail "removed import not pointed out"

CHECK_ROOT="$ROOT" "$SCRIPT" >"$work/out" 2>&1 && ok "this repository passes" || fail "this repository: $(cat "$work/out")"

[ "$failures" = 0 ] || { echo "$failures failed"; exit 1; }
