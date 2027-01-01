#!/usr/bin/env bash
# What moved from the autopilot skill to flow/ exists once (#3062; FR-017, FR-018, SC-004). Holds
# .claude/skills/speckit-autopilot/moved.toml to the files that are there:
#   - each file of the skill, of scripts/autopilot/ and of the issue-writing skill is listed once;
#   - a moved file's old place is a relative link to its new one;
#   - each path there was before the move still leads to a file, also for a branch from before it;
#   - no file outside flow/ repeats 6 lines in a row of a file of flow/, but for the listed exceptions.
# Runs in CI's `docs check` job, so also on a change of documentation alone. Python 3.11 or later.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fails=0

cat >"$tmp/check.py" <<'PY'
import collections, os, subprocess, sys, tomllib

root = sys.argv[1]
SKILL = ".claude/skills/speckit-autopilot"
AREAS = [SKILL, ".claude/skills/autopilot-issue", "scripts/autopilot"]
SOURCES = ("flow/steps/", "flow/presets/", "flow/micold_flow/")
LIST = SKILL + "/moved.toml"
BEFORE = "scripts/tests/fixtures/autopilot-moved/before.txt"
RUN, LEAST = 6, 60  # lines in a row; characters, so that a row of brackets is no passage
faults = []


def at(path):
    return os.path.join(root, path)


def git_files(*under):
    out = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", *under],
                         cwd=root, capture_output=True, text=True, check=True).stdout
    return sorted({path for path in out.split("\0") if path and os.path.lexists(at(path))})


try:
    with open(at(LIST), "rb") as handle:
        listed = tomllib.load(handle)
except (OSError, tomllib.TOMLDecodeError) as error:
    sys.exit(f"{LIST}: {error}")

# Each file once.
times = collections.Counter(list(listed.get("moved", {})))
dropped = []
for kind in ("own-step", "boardless", "dropped"):
    for group in listed.get(kind, []):
        if not group.get("why"):
            faults.append(f"{LIST}: a group of {kind} has no why: {', '.join(group.get('files', []))}")
        if kind == "dropped":
            dropped += group.get("files", [])
        times.update(group.get("files", []))
there = git_files(*AREAS)
faults += [f"{path} is not listed in {LIST}" for path in there if not times[path]]
faults += [f"{path} is listed {count} times in {LIST}" for path, count in sorted(times.items()) if count > 1]
faults += [f"{path} is listed in {LIST} and is not there" for path in sorted(times) if path not in dropped and path not in there]
faults += [f"{path} is listed as dropped and is still there" for path in dropped if path in there]

# What moved has one copy, and the old place leads to it.
for old, new in listed.get("moved", {}).items():
    if not os.path.islink(at(old)):
        faults.append(f"{old} is not a link: {new} holds what moved")
        continue
    goal = os.path.normpath(os.path.join(os.path.dirname(old), os.readlink(at(old))))
    if os.path.isabs(os.readlink(at(old))) or goal != new:
        faults.append(f"{old} leads to {os.readlink(at(old))}, not by a relative link to {new}")
    elif not new.startswith("flow/") or os.path.islink(at(new)) or not os.path.isfile(at(new)):
        faults.append(f"{old} is listed as moved to {new}, which is no file of flow/")

# Each path from before the move.
with open(at(BEFORE), encoding="utf-8") as handle:
    faults += [f"{path} was there before the move and leads to no file" for path in handle.read().split()
               if not os.path.isfile(at(path))]


# No second copy.
def passages(path):
    if os.path.islink(at(path)) or not os.path.isfile(at(path)):
        return
    try:
        with open(at(path), encoding="utf-8") as handle:
            lines = [line for line in (" ".join(raw.split()) for raw in handle) if line]
    except UnicodeDecodeError:
        return
    for start in range(len(lines) - RUN + 1):
        window = tuple(lines[start:start + RUN])
        if sum(map(len, window)) >= LEAST:
            yield window


files = git_files()
moved_text = {}
for path in files:
    if path.startswith(SOURCES):
        for passage in passages(path):
            moved_text.setdefault(passage, path)
repeats = set()
for path in files:
    if not path.startswith(("flow/", "specs/")):
        repeats.update((path, moved_text[p]) for p in passages(path) if p in moved_text)
excepted = set()
for one in listed.get("copy", []):
    excepted.add((one.get("file"), one.get("of")))
    if not one.get("why"):
        faults.append(f"{LIST}: the exception for {one.get('file')} has no why")
faults += [f"{path} repeats a passage of {source}" for path, source in sorted(repeats - excepted)]
faults += [f"{LIST}: {path} repeats nothing of {source}: take the exception out" for path, source in sorted(excepted - repeats)]

for fault in faults:
    print(fault)
sys.exit(1 if faults else 0)
PY

# expect <name> <tree> [<regex of a line>...]: without a regex the tree holds; with them it fails and says each.
expect() {
  local name="$1" tree="$2" out code=0 line
  shift 2
  out="$(python3 -I "$tmp/check.py" "$tree" 2>&1)" || code=$?
  if [ "$#" -eq 0 ]; then
    [ "$code" -eq 0 ] && { echo "ok   $name"; return; }
  elif [ "$code" -eq 1 ]; then
    for line in "$@"; do grep -qE -- "$line" <<<"$out" || break; line=""; done
    [ -z "$line" ] && { echo "ok   $name"; return; }
  fi
  echo "FAIL $name (exit $code): $(head -20 <<<"$out")"
  fails=1
}

expect "this repository" "$ROOT"

S=.claude/skills/speckit-autopilot
LIST=$S/moved.toml
# A copy of what the rules read, with its links, as a small repository.
cp_tree() {
  local d
  d="$(mktemp -d "$tmp/tree.XXXX")"
  (cd "$ROOT" && tar -cf - --exclude=__pycache__ $S .claude/skills/autopilot-issue scripts/autopilot \
    scripts/tests/fixtures/autopilot-moved flow/steps flow/presets flow/micold_flow) | tar -xf - -C "$d"
  git -C "$d" init -q -b main
  printf '%s\n' "$d"
}

d="$(cp_tree)"
expect "a copy of the tree holds" "$d"

d="$(cp_tree)"; echo 'echo new' >"$d/scripts/autopilot/new.sh"
expect "a file that is not listed" "$d" '^scripts/autopilot/new\.sh is not listed'

d="$(cp_tree)"; printf '\n[[own-step]]\nwhy = "twice"\nfiles = ["scripts/autopilot/hold.sh"]\n' >>"$d/$LIST"
expect "a file listed twice" "$d" '^scripts/autopilot/hold\.sh is listed 2 times'

d="$(cp_tree)"; rm "$d/scripts/autopilot/hold.sh"
expect "a listed file that is gone" "$d" '^scripts/autopilot/hold\.sh is listed .* and is not there'

d="$(cp_tree)"; echo 'echo old' >"$d/scripts/autopilot/old.sh"
printf '\n[[dropped]]\nwhy = "nothing uses it"\nfiles = ["scripts/autopilot/old.sh"]\n' >>"$d/$LIST"
expect "a dropped file that is still there" "$d" '^scripts/autopilot/old\.sh is listed as dropped and is still there'
rm "$d/scripts/autopilot/old.sh"
expect "a dropped file that is gone" "$d"

d="$(cp_tree)"; echo 'echo new' >"$d/scripts/autopilot/new.sh"
printf '\n[[own-step]]\nfiles = ["scripts/autopilot/new.sh"]\n' >>"$d/$LIST"
expect "a group without its reason" "$d" 'a group of own-step has no why: scripts/autopilot/new\.sh'

d="$(cp_tree)"; rm "$d/$S/rubrics/spec.md"; cp "$d/flow/steps/review-spec/rubric.md" "$d/$S/rubrics/spec.md"
expect "a second copy in the old place of a moved file names both files" "$d" \
  "^$S/rubrics/spec\.md is not a link: flow/steps/review-spec/rubric\.md" \
  "^$S/rubrics/spec\.md repeats a passage of flow/steps/review-spec/rubric\.md"

d="$(cp_tree)"; ln -sfn ../../../../flow/steps/review-patch/rubric.md "$d/$S/rubrics/spec.md"
expect "a link to another file" "$d" "^$S/rubrics/spec\.md leads to .*, not by a relative link to flow/steps/review-spec/rubric\.md"

d="$(cp_tree)"; rm "$d/$S/phases/1-spec.md"
sed -i "\|\"$S/phases/1-spec.md\",|d" "$d/$LIST"
expect "a path from before the move that leads nowhere" "$d" "^$S/phases/1-spec\.md was there before the move and leads to no file"

d="$(cp_tree)"; mkdir -p "$d/docs"
grep -v '^[[:space:]]*$' "$d/flow/steps/review-spec/rubric.md" | sed -n 1,8p >"$d/docs/copy.md"
expect "a passage of flow/ copied elsewhere" "$d" '^docs/copy\.md repeats a passage of flow/steps/review-spec/rubric\.md'
printf '\n[[copy]]\nfile = "docs/copy.md"\nof = "flow/steps/review-spec/rubric.md"\nwhy = "boardless runs"\n' >>"$d/$LIST"
expect "a listed exception" "$d"
sed -i 's/^why = "boardless runs"$/why = ""/' "$d/$LIST"
expect "a listed exception without its reason" "$d" 'the exception for docs/copy\.md has no why'
sed -i 's/^why = ""$/why = "boardless runs"/' "$d/$LIST"; rm "$d/docs/copy.md"
expect "an exception that repeats nothing" "$d" 'docs/copy\.md repeats nothing of flow/steps/review-spec/rubric\.md'

# A branch from before the move has its own files in the old places; with its next merge of main it has the links.
d="$(cp_tree)"
g() { git -C "$d" -c user.email=t@t -c user.name=t "$@"; }
links=()
for link in "$d/$S/rubrics/"*.md; do [ -L "$link" ] && links+=("${link#"$d/"}"); done
for old in "${links[@]}"; do rm "$d/$old"; echo "the text of $old from before the move" >"$d/$old"; done
g add -A; g commit -qm before; g branch before
for old in "${links[@]}"; do rm "$d/$old"; cp -P "$ROOT/$old" "$d/$old"; done
g add -A; g commit -qm moved; g checkout -q before; echo work >"$d/work.txt"; g add -A; g commit -qm work
if g merge -q --no-edit main >/dev/null 2>&1; then
  expect "a branch from before the move, after its merge of main" "$d"
else
  echo "FAIL a branch from before the move does not merge main"
  fails=1
fi

exit "$fails"
