#!/usr/bin/env bash
# Completeness check for a documentation-only change (#2476). Runs in seconds, judges no wording.
#
#   check-doc-set-complete.sh <base-ref> <head-ref>
#
# For every doc set the change touches, every file the set requires is present at <head-ref>:
#   - a spec directory `specs/<NNN>-*`: an existing one keeps the spec.md, plan.md and tasks.md it had at
#     the merge base (deleting one turns this red); a new one has spec.md, and plan.md beside tasks.md;
#   - a skill `.claude/skills/<name>`: SKILL.md with `name:` and `description:` frontmatter;
#   - an agent `.claude/agents/<name>.md`: the same frontmatter;
#   - a Markdown file of a touched skill, or a touched agent: every relative link points at a file that exists.
# A set deleted whole (no file left at <head-ref>) is an intended removal and passes. Prints one line
# per problem to stderr and exits 1; exits 0 and prints `complete` otherwise.
set -uo pipefail

if [ "$#" -ne 2 ]; then echo "usage: $0 <base-ref> <head-ref>" >&2; exit 2; fi
base="$1"; head="$2"
git rev-parse --verify --quiet "$base^{commit}" >/dev/null || { echo "base ref unavailable: $base" >&2; exit 2; }
git rev-parse --verify --quiet "$head^{commit}" >/dev/null || { echo "head ref unavailable: $head" >&2; exit 2; }
mb="$(git merge-base "$base" "$head")" || { echo "no merge base" >&2; exit 2; }

problems=0
fail() { echo "INCOMPLETE: $*" >&2; problems=$((problems + 1)); }
has() { git cat-file -e "$1:$2" 2>/dev/null; } # <ref> <path>
show() { git show "$head:$1" 2>/dev/null; }

changed="$(git -c core.quotePath=false diff --name-only --no-renames "$mb" "$head")" || { echo "cannot list changes" >&2; exit 2; }

# Frontmatter: the first line is `---` and the block before the closing `---` has both keys.
frontmatter_ok() { # <path>
  show "$1" | awk '
    NR == 1 { if ($0 != "---") exit 1; next }
    /^---[[:space:]]*$/ { done = 1; exit }
    /^name:[[:space:]]*[^[:space:]]/ { n = 1 }
    /^description:[[:space:]]*[^[:space:]]/ { d = 1 }
    END { exit !(done && n && d) }'
}

links_ok() { # <path>: relative Markdown links resolve, outside fenced code
  local file="$1" dir target
  dir="$(dirname "$file")"
  show "$file" | awk '/^```/ { f = !f; next } !f' | grep -o '\]([^)]*)' | sed 's/^](//; s/)$//' |
    while IFS= read -r target; do
      target="${target%% *}"; target="${target%%#*}"
      case "$target" in '' | http://* | https://* | mailto:* | /* | '<'* | '$'* | *'<'* | *'{'*) continue ;; esac
      p="$(realpath -m --relative-to=/ "/$dir/$target")"
      has "$head" "$p" || git ls-tree "$head" -- "$p/" 2>/dev/null | grep -q . || echo "$file -> $target"
    done
}

declare -A seen_spec seen_skill
while IFS= read -r path; do
  [ -n "$path" ] || continue
  case "$path" in
    .claude/agents/*.md)
      has "$head" "$path" && while IFS= read -r l; do fail "broken link $l"; done < <(links_ok "$path") ;;
  esac
  case "$path" in
    specs/[0-9]*/*)
      d="${path%%/*}/$(cut -d/ -f2 <<<"$path")"
      [ -n "${seen_spec[$d]:-}" ] && continue
      seen_spec[$d]=1
      [ -n "$(git ls-tree -r --name-only "$head" -- "$d/")" ] || continue # removed whole
      if [ -n "$(git ls-tree -r --name-only "$mb" -- "$d/")" ]; then
        # An existing directory: what it had must stay (older ones never had every file).
        for f in spec.md plan.md tasks.md; do
          has "$head" "$d/$f" || ! has "$mb" "$d/$f" || fail "$d/$f was deleted"
        done
      else
        # A new directory: the files the autopilot expects.
        has "$head" "$d/spec.md" || fail "$d/spec.md is missing"
        ! has "$head" "$d/tasks.md" || has "$head" "$d/plan.md" || fail "$d/plan.md is missing (tasks.md needs it)"
      fi ;;
    .claude/skills/*/*)
      d="$(cut -d/ -f1-3 <<<"$path")"
      [ -n "${seen_skill[$d]:-}" ] && continue
      seen_skill[$d]=1
      [ -n "$(git ls-tree -r --name-only "$head" -- "$d/")" ] || continue
      if has "$head" "$d/SKILL.md"; then frontmatter_ok "$d/SKILL.md" || fail "$d/SKILL.md lacks name or description frontmatter"
      else fail "$d/SKILL.md is missing"; fi
      # A touched skill: every Markdown file in it, since deleting a target breaks a file not in the diff.
      while IFS= read -r m; do
        while IFS= read -r l; do fail "broken link $l"; done < <(links_ok "$m")
      done < <(git ls-tree -r --name-only "$head" -- "$d/" | grep '\.md$') ;;
    .claude/agents/*.md)
      if has "$head" "$path"; then frontmatter_ok "$path" || fail "$path lacks name or description frontmatter"; fi ;;
  esac
done <<<"$changed"

if [ "$problems" -gt 0 ]; then exit 1; fi
echo complete
