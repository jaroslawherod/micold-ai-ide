#!/usr/bin/env bash
# The keep-list check of #2492 (FR-001, research R1): a removal PR names the modules it deletes and
# this fails when the code that stays still refers to one.
#
#   check-removed-paths.sh [--also <path>]... <module>...
#
# For each module it greps the Rust sources under crates/ for `crate::<module>`,
# `micold_core::<module>`, `super::<module>` and `use <module>::`, outside the module's own files
# (`crates/*/src/<module>/` and `crates/*/src/<module>.rs`) and outside every `--also` path (a file
# or directory the same PR deletes, such as the module's tests). Exit 0: none found. Exit 1: each
# hit is printed as `file:line: text`. Exit 2: usage. CHECK_ROOT overrides the repository root.

set -euo pipefail

usage() { echo "usage: check-removed-paths.sh [--also <path>]... <module>..." >&2; exit 2; }

ROOT="${CHECK_ROOT:-$(git -C "$(dirname "$0")" rev-parse --show-toplevel)}"
also=()
modules=()
while [ $# -gt 0 ]; do
  case "$1" in
    --also) [ $# -ge 2 ] || usage; also+=("$2"); shift 2 ;;
    -*) usage ;;
    *) modules+=("$1"); shift ;;
  esac
done
[ ${#modules[@]} -gt 0 ] || usage

hits=0
for module in "${modules[@]}"; do
  [[ "$module" =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || { echo "check-removed-paths: not a module name: $module" >&2; exit 2; }
  pattern="(crate|micold_core|super)::${module}\\b|\\buse ${module}::"
  while IFS= read -r line; do
    file="${line%%:*}"
    rel="${file#"$ROOT"/}"
    case "$rel" in
      crates/*/src/"$module"/*|crates/*/src/"$module".rs) continue ;;
    esac
    skip=0
    for path in "${also[@]+"${also[@]}"}"; do
      case "$rel" in "$path"|"${path%/}"/*) skip=1 ;; esac
    done
    [ "$skip" = 1 ] && continue
    echo "${rel}:${line#*:}"
    hits=$((hits + 1))
  done < <(grep -rnE --include='*.rs' -- "$pattern" "$ROOT/crates" || true)
done

if [ "$hits" -gt 0 ]; then
  echo "check-removed-paths: $hits reference(s) to a removed module remain" >&2
  exit 1
fi
echo "check-removed-paths: no reference to ${modules[*]} outside its own files"
