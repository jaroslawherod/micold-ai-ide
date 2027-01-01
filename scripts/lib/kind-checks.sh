#!/usr/bin/env bash
# #2850: which kind checks run on a pull request and which only in the full set, from
# scripts/ci/ci-kind-checks.txt (the format is in that file). Sourced, never run; the caller sets ROOT.

# kind_checks_of <scope> <suite or script>: the checks declared so, one per line.
kind_checks_of() { awk -F'|' -v s="$1" -v g="$2" '$1 == s && $2 == g { print $3 }' "${KIND_CHECKS:-$ROOT/scripts/ci/ci-kind-checks.txt}"; }

# kind_set_args <suite> <set> [test filter]: the libtest arguments that run the suite's half of the set, on one line.
# `pr`: the tests declared for pull requests (those the filter names). `full`: `--skip` of each of them, so a test nobody
# declared runs too. Empty: nothing, the whole suite runs. libtest takes substrings:
# scripts/tests/e2e-inventory.test.sh refuses a name that is part of another.
kind_set_args() {
  local names
  case "$2" in
    '') return 0 ;;
    pr | full) ;;
    *) echo "MICOLD_E2E_SET is '$2', expected pr, full or unset" >&2; return 2 ;;
  esac
  names="$(kind_checks_of pr "$1" | grep -F -e "${3:-}")" || names=""
  if [ "$2" = full ]; then
    # shellcheck disable=SC2086 # one name per word
    [ -z "$names" ] || printf -- '--skip %s ' $names
  elif [ -n "$names" ]; then
    tr '\n' ' ' <<<"$names"
  else
    echo "no test of the suite $1 is declared for pull requests in scripts/ci/ci-kind-checks.txt" >&2
    return 2
  fi
}

# kind_step <script> <step>: whether the script runs that step here: always, but for a step declared for the full set in a
# shard of the pull request set. A step declared `full` needs this call in its script (`if kind_step e2e-kind-x.sh A5; then`).
kind_step() { [ "${MICOLD_E2E_SET:-}" != pr ] || ! grep -qxF -e "$2" <<<"$(kind_checks_of full "$1")"; }
