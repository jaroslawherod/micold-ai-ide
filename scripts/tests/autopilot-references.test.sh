#!/usr/bin/env bash
# No tracked file points to an autopilot script or a skill that is not there (#3021 removed the
# script-based coordinator). Past specs, the changelog and the design records may name removed files.
set -uo pipefail
cd "$(git rev-parse --show-toplevel)" || exit 1
failures=0
# refs <regex>: the distinct matches in the tracked files that must stay current. `flow/tests` and the
# framework's image check write the skills of an example project (#3060), like the Rust fixtures in `crates`.
refs() { git grep -hoE "$1" -- . ':!scripts/tests' ':!scripts/dev' ':!crates' ':!flow/tests' ':!scripts/checks/flow-plugin-smoke.py' ':!specs' ':!CHANGELOG.md' ':!docs/design' ':!.specify/memory/constitution-history.md' | sort -u; }
while read -r f; do
  [ -z "$f" ] || [ -f "$f" ] || { echo "FAIL a file names $f, which does not exist"; failures=1; }
done < <(refs 'scripts/autopilot/[A-Za-z0-9_-]+\.(sh|py)')
while read -r d; do
  [ -z "$d" ] || [ -d "$d" ] || { echo "FAIL a file names $d, which does not exist"; failures=1; }
done < <(refs '\.claude/skills/[a-z][a-z-]*[a-z]')
[ "$failures" -eq 0 ] && echo "ok   every named autopilot script and skill exists"
exit "$failures"
