#!/usr/bin/env bash
# One epic, both kinds of runs (#3062, FR-018): a run without a board (plan-tasks.sh, issue.sh) and a
# task on the board (`micold-flow epic`) write the same marks. Each side finds the other's issues, both
# count the same closed ones, and a closed epic is left as it is. A stand-in `gh` keeps the issues in one
# file; no case touches GitHub.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"; S="$ROOT/scripts/autopilot"; F="$ROOT/flow/bin/micold-flow"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
failures=0
mkdir -p "$tmp/bin"

# The stand-in: the `gh` subcommands of the scripts and the `gh api` calls of the helpers, on one state.
cat >"$tmp/bin/gh" <<'STUB'
#!/usr/bin/env python3
import json, os, re, subprocess, sys, urllib.parse

state_path = os.environ["GH_STATE"]
with open(state_path) as handle:
    state = json.load(handle)
args = sys.argv[1:]


def save():
    with open(state_path, "w") as handle:
        json.dump(state, handle)


def option(name, default=None):
    return args[args.index(name) + 1] if name in args else default


def say(value, query=None):
    if query:
        ran = subprocess.run(["jq", "-r", query], input=json.dumps(value), capture_output=True, text=True, check=True)
        sys.stdout.write(ran.stdout)
    else:
        print(json.dumps(value))


def row(number):
    issue = state["issues"][str(number)]
    return dict(issue, number=number, id=number * 1000, created_at="2026-01-01T00:00:00Z",
                author_association="OWNER", user={"login": "worker"})


def add(title, body, labels):
    number = state["next"] = state["next"] + 1
    state["issues"][str(number)] = {"title": title, "body": body, "state": "open", "labels": labels}
    return number


def fail(status, message):
    print(json.dumps({"message": message}))
    print(f"gh: {message} (HTTP {status})", file=sys.stderr)
    sys.exit(1)


def api():
    method, path, fields, query, rest = "GET", None, {}, None, iter(args[1:])
    for word in rest:
        if word == "-X":
            method = next(rest)
        elif word in ("-f", "-F"):
            key, _, value = next(rest).partition("=")
            fields[key] = int(value) if word == "-F" and value.isdigit() else value
        elif word == "-q":
            query = next(rest)
        elif word == "--input":
            next(rest)
            fields = json.load(sys.stdin)
        else:
            path = word
    path, _, _ = path.partition("?")
    if path == "user":
        return say({"login": "worker"}, query)
    parts = path.split("/")[3:]  # behind repos/<owner>/<name>
    assert parts[0] == "issues", path
    parts = parts[1:]
    page = int(dict(urllib.parse.parse_qsl(sys.argv[-1].partition("?")[2] or "page=1")).get("page", 1))
    if not parts:
        if method == "POST":
            number = add(fields["title"], fields["body"], fields.get("labels", []))
            save()
            return say(row(number), query)
        return say([row(int(n)) for n in state["issues"]] if page == 1 else [], query)
    if parts[0] == "comments":
        for rows in state["comments"].values():
            for one in rows:
                if one["id"] == int(parts[1]):
                    one["body"] = fields["body"]
                    save()
                    return say(one, query)
    number, kind = int(parts[0]), "/".join(parts[1:])
    if str(number) not in state["issues"]:
        fail(404, "Not Found")
    if not kind:
        if method == "PATCH":
            state["issues"][str(number)].update(fields)
            save()
        return say(row(number), query)
    if kind == "comments":
        rows = state["comments"].setdefault(str(number), [])
        if method == "POST":
            comment(number, fields["body"])
            save()
            return say(rows[-1], query)
        return say(rows if page == 1 else [], query)
    if kind == "parent":
        parent = next((epic for epic, subs in state["subs"].items() if number in subs), None)
        if parent is None:
            fail(404, "Not Found")
        return say(row(int(parent)), query)
    if kind == "timeline":
        return say([], query)
    held, key = {"sub_issues": (state["subs"], "sub_issue_id"),
                 "dependencies/blocked_by": (state["blocked"], "issue_id")}[kind]
    if method == "POST":
        other = int(fields[key]) // 1000
        if other in held.get(str(number), []):
            fail(422, "Validation Failed")
        held.setdefault(str(number), []).append(other)
        save()
        return say(row(number), query)
    return say([row(one) for one in held.get(str(number), [])] if page == 1 else [], query)


def comment(number, body):
    state["comment_id"] += 1
    state["comments"].setdefault(str(number), []).append(
        {"id": state["comment_id"], "body": body, "author_association": "OWNER", "user": {"login": "worker"}})


command = " ".join(args[:2])
if args[0] == "api":
    api()
elif command == "issue list":
    say([row(int(n)) for n in state["issues"]])
elif command == "issue create":
    labels = [args[i + 1] for i, word in enumerate(args) if word == "--label"]
    with open(option("--body-file")) as handle:
        number = add(option("--title"), handle.read(), labels)
    save()
    print(f"https://github.com/o/r/issues/{number}")
elif command == "issue view":
    say(dict(row(int(args[2])), state=row(int(args[2]))["state"].upper()), option("-q"))
elif command == "issue edit":
    if "--body-file" in args:
        with open(option("--body-file")) as handle:
            state["issues"][args[2]]["body"] = handle.read()
        save()
elif command == "issue close":
    state["issues"][args[2]]["state"] = "closed"
    comment(int(args[2]), option("--comment", ""))
    save()
elif command == "issue comment":
    comment(int(args[2]), option("--body"))
    save()
STUB
chmod +x "$tmp/bin/gh"
export PATH="$tmp/bin:$PATH" PYTHONPATH="$ROOT/flow" PYTHONDONTWRITEBYTECODE=1
export AUTOPILOT_PROJECT_ID=""

# A checkout whose origin names the repository, for `micold-flow`.
git init -q -b main "$tmp/co"; git -C "$tmp/co" remote add origin https://github.com/o/r.git
cd "$tmp/co" || exit 1

cat >"$tmp/plan.yml" <<'Y'
epic: 50
mode: issue
tracker: github
goal: "A cart that can be paid."
scope:
  - "the cart"
out_of_scope: []
dependency_order: "M1, then M2."
risks: []
decisions: []
milestones:
  - id: M1
    title: "Part 1"
    goal: "Part 1 is there."
    acceptance:
      - "It does 1"
    tests:
      - "test_1"
    depends: []
    flow: feature
    effort: default
  - id: M2
    title: "Part 2"
    goal: "Part 2 is there."
    acceptance:
      - "It does 2"
    tests:
      - "test_2"
    depends: [M1]
    flow: feature
    effort: default
Y

# fresh <name>: an epic #50 whose text holds the same plan.
fresh() {
  export GH_STATE="$tmp/$1.json"
  (cd "$ROOT/flow" && python3 -c '
import json, sys
from tests.test_epic import epic_text
print(json.dumps({"issues": {"50": {"title": "Cart", "body": epic_text(), "state": "open", "labels": []}},
                  "subs": {}, "blocked": {}, "comments": {}, "next": 100, "comment_id": 0}))') >"$GH_STATE"
}
body() { jq -r '.issues["50"].body' "$GH_STATE"; }
count() { jq -r '.issues | length' "$GH_STATE"; }
listed() { body | sed -n '/plan:tasks:start/,/plan:tasks:end/p'; }
check() { # <name> <want-exit> <want-regex> <cmd...>
  local name=$1 want=$2 re=$3; shift 3; local out code
  out="$("$@" 2>&1)"; code=$?
  if [ "$code" != "$want" ] || ! grep -qE -- "$re" <<<"$out"; then
    failures=$((failures + 1)); echo "FAIL $name: exit $code (want $want), output:"; sed 's/^/    /' <<<"$out"
  else echo "ok   $name"; fi
}
same() { # <name> <got> <want>
  if [ "$2" = "$3" ]; then echo "ok   $1"; else failures=$((failures + 1)); echo "FAIL $1: got '$2', want '$3'"; fi
}
sealed() { # the board's plan task reviews and seals the plan before it adds issues
  local digest
  digest="$("$F" epic read 50 | sed -n 's/^digest: //p')"
  "$F" epic seal 50 --reviewed "$digest" >/dev/null
}

# A run without a board first, then a task on the board.
fresh boardless
check "plan-tasks.sh creates an issue for each milestone" 0 'PLAN_TASKS 2 created, 0 existing' "$S/plan-tasks.sh" "$tmp/plan.yml" --apply
check "issue.sh marks the plan done" 0 'ISSUE_PLAN_DONE #50 2' "$S/issue.sh" plan 50 2
check "a plan from a boardless run has no seal" 1 'no seal' "$F" epic issues 50
sealed
list="$(listed)"; made="$(count)"
check "epic issues finds the issues of plan-tasks.sh" 0 '^TASK M2 #102 exists' "$F" epic issues 50
check "and creates none" 0 'PLAN_TASKS 0 created, 2 existing, 2 total' "$F" epic issues 50
same "no issue was added" "$(count)" "$made"
same "the epic's list is as it was" "$(listed)" "$list"
check "issue.sh done counts the first" 0 'EPIC_PROGRESS #50 1/2' "$S/issue.sh" done 101 5
check "epic progress counts the same" 0 'epic #50: milestones: 1/2' "$F" epic progress 101 --pr 5
check "the status line says it" 0 'plan:status --> plan: done, milestones: 1/2' body
check "issue.sh done closes the epic with the last one" 0 'EPIC_CLOSED #50' "$S/issue.sh" done 102 6
before="$(jq -S . "$GH_STATE")"
check "epic progress on an epic closed without the board does nothing" 0 'epic #50 is closed: nothing to do' "$F" epic progress 102 --pr 6
same "and changes nothing" "$(jq -S . "$GH_STATE")" "$before"

# A task on the board first, then a run without a board.
fresh board
sealed
check "epic issues creates an issue for each milestone" 0 'PLAN_TASKS 2 created, 0 existing' "$F" epic issues 50
list="$(listed)"; made="$(count)"
check "plan-tasks.sh finds them" 0 '^TASK M1 #101 exists' "$S/plan-tasks.sh" "$tmp/plan.yml" --apply
check "and creates none" 0 'PLAN_TASKS 0 created, 2 existing, 2 total' "$S/plan-tasks.sh" "$tmp/plan.yml" --apply
same "no issue was added" "$(count)" "$made"
same "the epic's list is as it was" "$(listed)" "$list"
check "issue.sh done counts an issue that epic issues made" 0 'EPIC_PROGRESS #50 1/2' "$S/issue.sh" done 101 5
check "epic progress counts the same" 0 'epic #50: milestones: 1/2' "$F" epic progress 101

[ "$failures" -eq 0 ] || exit 1
