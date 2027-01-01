#!/usr/bin/env bash
#
# micold-core is not optimised in dev and test builds (#3402): compiling its unit-test binary is the
# largest step of a core test, and any opt-level adds about 0.5 GiB to it, past what the wrapper's
# memory floor allows for (scripts/dev/build-lock.sh, docs/development/shared-build.md).

set -u

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"

# optimised <manifest>: each dev or test profile section that sets an opt-level reaching micold-core.
optimised() {
  awk '
    /^\[/ { section = $0; gsub(/["\047 ]/, "", section) }
    section ~ /^\[profile\.(dev|test)(\.package\.micold-core)?\]$/ &&
      /^[ \t]*opt-level[ \t]*=/ && $0 !~ /=[ \t]*0[ \t]*(#.*)?$/ { print section }
  ' "$1"
}

cases=0
failures=0
expect() { # <name> <wanted output> <manifest>
  local out
  cases=$((cases + 1))
  out="$(optimised "$3")"
  if [ "$out" = "$2" ]; then
    printf 'ok   %s\n' "$1"
  else
    failures=$((failures + 1))
    printf 'FAIL %s\n     wanted: %s\n     got: %s\n' "$1" "$2" "$out"
  fi
}

d="$(mktemp -d)"
trap 'rm -rf "${d:?}"' EXIT
printf '[profile.dev.package.micold-core]\nopt-level = 1\n' >"$d/core.toml"
printf '[profile.test]\nopt-level = "s"\n' >"$d/all.toml"
printf '[profile.dev.package.sha2]\nopt-level = 3\n[profile.release]\nopt-level = 3\n' >"$d/other.toml"

expect "an override for micold-core is found" '[profile.dev.package.micold-core]' "$d/core.toml"
expect "so is one for a whole profile" '[profile.test]' "$d/all.toml"
expect "another crate and the release profile are left alone" '' "$d/other.toml"
expect "the workspace does not optimise micold-core in dev or test" '' "$ROOT/Cargo.toml"

printf '\n%d case(s), %d failure(s)\n' "$cases" "$failures"
[ "$failures" -eq 0 ]
