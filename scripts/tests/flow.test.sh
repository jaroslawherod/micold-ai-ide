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
echo "flow: passed"
