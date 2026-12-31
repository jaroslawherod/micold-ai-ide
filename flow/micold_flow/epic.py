"""`micold-flow epic`: the plan of an epic, one issue for each of its milestones, its status line and its end
(contracts/helpers.md). Every write is looked for before it is made, so a call that stopped half way is made again."""

import hashlib
import json
import re
from pathlib import Path

from . import github, milestones
from .worktrees import Worktree

START, END = "<!-- plan:start -->", "<!-- plan:end -->"
LIST_START, LIST_END = "<!-- plan:tasks:start -->", "<!-- plan:tasks:end -->"
# Today's line, which a run without the board writes too.
STATUS = "<!-- plan:status -->"
MOST = 12
FLOWS = ("bug", "bugfix", "feature", "chore")
EFFORTS = ("low", "medium", "high", "default")
PARTS = ("Goal", "Scope", "Out of scope", "Dependency order", "Risks", "Decisions", "Milestones")
# How often a text is written again that another changed at the same time.
WRITES = 3
_BULLET = re.compile(r"^\s*(?:[-*+]|\d+[.)])\s+(.*)")
# A span of code, which is text also where it holds a comment's mark, or else a comment.
_COMMENT = re.compile(r"(?<!`)(`+)(?!`)(?:(?!\n[ \t]*\n|\n[ \t]*(?:[-*+]|\d+[.)])\s).)+?(?<!`)\1(?!`)|<!--.*?-->", re.S)
_RULE = re.compile(r"^\s*([-*_])(?:\s*\1){2,}\s*$")
_ITEM = re.compile(r"^\s*- \[[ xX]\] #(\d+)")
_SEAL = re.compile(r"^<!-- plan:reviewed ([0-9a-f]{64}) -->\n?", re.M)
_CLAIM = re.compile(r"^<!-- epic-closing:(\d+):(\d+):(\d+)(:ended)? -->")


class Not(Exception):
    """What was asked for does not hold, and why."""


class Misuse(Exception):
    """The call itself is wrong."""


# The plan and its form


def _lf(text):
    return (text or "").replace("\r\n", "\n").replace("\r", "\n")


def marked(text):
    """The text between the two marks of a plan section, each on its own line; None without them."""
    found = re.search(rf"^{START}[ \t]*\n(.*?)^{END}[ \t]*$", _lf(text), re.M | re.S)
    return found[1] if found else None


def _cells(line):
    """The cells of a table row."""
    return [cell.strip() for cell in re.split(r"(?<!\\)\|", line.strip().removeprefix("|").removesuffix("|"))]


def digest(plan):
    """What a review is bound to: the plan without what a run writes into it after the review."""
    lines, column, milestones_table = [], None, False
    for line in _lf(plan).split("\n"):
        line = line.rstrip()
        heading = re.match(r"^#+\s+(.*)", line)
        if heading:
            milestones_table = heading[1].casefold() == "milestones"
        if milestones_table and line.startswith("|"):
            cells = _cells(line)
            if column is None and "Task" in cells:
                column = cells.index("Task")
            if column is not None and len(cells) > column:
                del cells[column]
                line = "| " + " | ".join(cells) + " |"
        else:
            column = None
        lines.append(line)
    return hashlib.sha256("\n".join(lines).encode("utf-8")).hexdigest()


def _under(lines, title, level):
    """The lines under the heading `title` of this level, up to the next one of its level or above; None without it."""
    for at, line in enumerate(lines):
        found = re.match(r"^(#+)\s+(.*?)\s*$", line)
        if found and len(found[1]) == level and found[2].casefold() == title.casefold():
            body = []
            for rest in lines[at + 1:]:
                above = re.match(r"^(#+)\s", rest)
                if above and len(above[1]) <= level:
                    break
                body.append(rest)
            return body
    return None


def _section(lines):
    """Goal, acceptance and tests of the lines under a milestone's heading."""
    goal, lists, into, joins = [], {"Acceptance": [], "Tests": []}, None, False
    for line in _COMMENT.sub(lambda found: found[0] if found[1] else "", "\n".join(lines)).split("\n"):
        head = re.match(r"^\*\*(Acceptance|Tests)\*\*\s*$", line.strip())
        if head:
            into = lists[head[1]]
        elif into is None:
            goal.append(line)
        elif _RULE.match(line):  # a rule across the page parts two items and is none
            joins = False
        elif item := _BULLET.match(line):
            into.append(item[1].strip())
            joins = True
        elif line.strip() in ("", "None."):  # "None." is what the form writes for an empty list
            joins = False
        elif into and (joins or line[:1].isspace()):
            into[-1] += " " + line.strip()
        else:
            into.append(line.strip())
            joins = True
    return "\n".join(goal).strip(), lists["Acceptance"], lists["Tests"]


def parse(plan):
    """The milestones of a plan in its order, and every fault of its form."""
    lines = _lf(plan).split("\n")
    faults = [f'the plan has no part "{part}"' for part in PARTS
              if not any(line.strip() for line in _under(lines, part, 3) or [])]
    body = _under(lines, "Milestones", 3) or []
    rows = [_cells(line) for line in body if line.startswith("|")]
    rows = [row for row in rows if row[0] != "ID" and not set("".join(row)) <= set("-: ")]
    sections = {}
    heads = [(at, re.match(r"^####\s+(\S+)\s*(.*?)\s*$", line)) for at, line in enumerate(body)]
    heads = [(at, head) for at, head in heads if head]
    for number, (at, head) in enumerate(heads):
        until = heads[number + 1][0] if number + 1 < len(heads) else len(body)
        sections[head[1]] = (head[2], *_section(body[at + 1:until]))
    if "Milestones" not in " ".join(faults) and not rows and not sections:
        faults.append("the plan has no milestone")
    if len(rows) > MOST:
        faults.append(f"{len(rows)} milestones, more than {MOST}: make a plan for each half")
    made, seen = [], []
    for row in rows:
        row += [""] * (5 - len(row))
        one, title, how, depends = row[:4]
        flow, _, effort = (part.strip() for part in how.partition(","))
        depends = [] if depends in ("", "-") else [name.strip() for name in depends.split(",")]
        if one in seen:
            faults.append(f"{one}: the id is used twice")
            continue
        if flow == "plan":
            faults.append(f"{one}: a milestone is never a plan")
        elif flow not in FLOWS:
            faults.append(f'{one}: unknown flow "{flow}": {", ".join(FLOWS)}')
        if effort not in EFFORTS:
            faults.append(f'{one}: unknown effort "{effort}": {", ".join(EFFORTS)}')
        faults += [f"{one}: depends on {name}, which is no earlier milestone" for name in depends if name not in seen]
        seen.append(one)
        if one not in sections:
            faults.append(f"{one} is in the table and has no section")
            continue
        named, goal, acceptance, tests = sections[one]
        if named != title:
            faults.append(f"{one}: the table and the section name it differently")
        faults += [f"{one}: no {what}" for what, value in (("goal", goal), ("acceptance", acceptance), ("tests", tests))
                   if not value]
        made.append({"id": one, "title": title, "flow": flow, "effort": effort, "depends": depends, "goal": goal,
                     "acceptance": acceptance, "tests": tests})
    faults += [f"{one} has a section and is not in the table" for one in sections if one not in seen]
    return made, faults


def _checked(plan, where):
    made, faults = parse(plan)
    if faults:
        raise Not(f"the plan in {where} does not hold:\n" + "\n".join(f"- {fault}" for fault in faults))
    return made


# Where the plan stands


def _issue(base, number):
    return github.api("GET", f"{base}/issues/{number}")


def _file_in_hand(root, epic):
    """The plan file of the checkout: its path and text, or None."""
    texts = [(path.relative_to(root).as_posix(), path.read_text(encoding="utf-8"))
             for path in sorted(Path(root).glob(f"specs/{epic}-*/plan.md"))]
    return _only([(path, text) for path, text in texts if marked(text) is not None])


def _only(plans):
    """The one plan file, as path and text, or None."""
    if len(plans) > 1:
        raise Not(f"more than one plan: {', '.join(path for path, _ in plans)}")
    return plans[0] if plans else None


def _file_merged(root, epic):
    """The plan file of the fetched default branch: its path and text, or None."""
    tree = Worktree("the checkout", str(root), None)
    commit, _ = milestones._commit(tree, None)
    wanted = re.compile(rf"specs/{epic}-[^/]+/plan\.md")
    texts = [(path, tree.show(commit, path)) for path in tree.names_at(commit, "specs") if wanted.fullmatch(path)]
    return _only([(path, text) for path, text in texts if marked(text) is not None])


def _in_hand(root, base, epic):
    """The plan as the worker has it: the epic's text, its section, and the file when it is one."""
    body = _lf(_issue(base, epic)["body"])
    plan = marked(body)
    if plan is not None:
        return body, plan, None
    file = _file_in_hand(root, epic)
    if not file:
        raise Not(f"there is no plan: neither #{epic} nor specs/{epic}-*/plan.md has the lines {START} and {END}")
    return body, marked(file[1]), file[0]


def check(root, base, epic):
    _, plan, path = _in_hand(root, base, epic)
    made = _checked(plan, path or f"#{epic}")
    return f"the plan of #{epic} holds: {len(made)} milestones"


def read(root, base, epic):
    _, plan, path = _in_hand(root, base, epic)
    return path if path else f"digest: {digest(plan)}\n\n{plan.strip()}"


def seal(root, base, epic, reviewed):
    _, plan, path = _in_hand(root, base, epic)
    _checked(plan, path or f"#{epic}")
    if path:
        return f"the plan in {path} holds: its review is bound to the commit, and it counts once that is merged"
    if reviewed is None:
        raise Misuse("the plan stands in the issue: give --reviewed with the digest that the reviewer named")

    def change(body):
        now = marked(body)
        if now is None or digest(now) != reviewed:
            raise Not("the plan changed after it was reviewed: review it again")
        body = _SEAL.sub("", body)
        return re.sub(rf"^{END}[ \t]*$\n?", lambda _: f"{END}\n<!-- plan:reviewed {reviewed} -->\n", body, count=1, flags=re.M)

    _rewrite(base, epic, change)
    return f"sealed {reviewed}"


# What stands on GitHub


def _rewrite(base, number, change):
    """Write the issue's text as `change` makes it of the text of just now, and read it back."""
    for _ in range(WRITES):
        before = _lf(_issue(base, number)["body"])
        after = change(before)
        if after == before:
            return
        github.api("PATCH", f"{base}/issues/{number}", {"body": after})
        if _lf(_issue(base, number)["body"]) == after:
            return
    raise Not(f"#{number} is changed by another while it is written: call this again")


def _marked_issues(base, epic, pattern):
    """The issues that carry a mark of this epic: among its sub-issues and all issues made since it, never by search.
    Gives them by what the pattern's first group says, the oldest first."""
    since = _issue(base, epic)["created_at"]
    rows = github.pages(f"{base}/issues/{epic}/sub_issues") + github.pages(f"{base}/issues?state=all&since={since}")
    login = github.own()
    found = {}
    for row in sorted(rows, key=lambda row: row["number"]):
        mark = re.search(pattern, _lf(row.get("body")))
        if mark and "pull_request" not in row and github.trusted(row, login):
            found.setdefault(mark[1], row)
    return found


def _link(base, number, kind, name, other, said, notes):
    """A sub-issue or blocked-by link that is not there yet. The texts name both ends, so a refusal stops nothing."""
    path = f"{base}/issues/{number}/{kind}"
    if any(row["number"] == other["number"] for row in github.pages(path)):
        return
    try:
        github.api("POST", path, {name: other["id"]})
    except github.Refused as error:
        notes.append(f"the {said} was refused, the text of the issue names it: {error}")


def _listed(body):
    """The lines of the epic's list of issues, by their numbers."""
    block = re.search(rf"^{LIST_START}[ \t]*\n(.*?)^{LIST_END}", body, re.M | re.S)
    return {int(item[1]): line for line in block[1].split("\n") if (item := _ITEM.match(line))} if block else {}


def _closed(base, numbers):
    return sum(_issue(base, number)["state"] == "closed" for number in numbers)


def _status(body, closed, total):
    """The text with today's status line, where it stands or at the end."""
    line = f"{STATUS} plan: done, milestones: {closed}/{total}"
    lines = body.split("\n")
    at = [number for number, one in enumerate(lines) if one.startswith(STATUS)]
    if not at:
        return body.rstrip("\n") + f"\n\n{line}\n"
    lines = [one for number, one in enumerate(lines) if number not in at[1:]]
    lines[at[0]] = line
    return "\n".join(lines)


def _list(base, body, items):
    """The text with these issues (names by number) in its list, in this order and before the others that are there; a
    line that is there stays as it is."""
    there = _listed(body)
    lines = [there.get(number, f"- [ ] #{number} {name}") for number, name in items.items()]
    lines += [line for number, line in there.items() if number not in items]
    block = "\n".join([LIST_START, *lines, LIST_END])
    old = re.compile(rf"^{LIST_START}[ \t]*\n.*?^{LIST_END}", re.M | re.S)
    body = old.sub(lambda _: block, body, count=1) if old.search(body) else body.rstrip("\n") + f"\n\n{block}\n"
    numbers = list(_listed(body))
    return _status(body, _closed(base, numbers), len(numbers))


# One issue for each milestone


def _issue_text(epic, one, numbers):
    """The text of a milestone's issue, with today's headings and marks."""
    accepted = one["acceptance"] + [f"Tests: {test}" for test in one["tests"]]
    parts = [f"## Goal\n\n{one['goal']}", f"## Scope\n\n- Milestone {one['id']} of the epic #{epic}: {one['title']}",
             "## Acceptance\n\n" + "\n".join(f"- {line}" for line in accepted)]
    if one["depends"]:
        parts.append("## Depends\n\n" + "\n".join(f"- #{numbers[name]}" for name in one["depends"]))
    blocked = [f"Blocked by: #{numbers[name]} ({name})" for name in one["depends"]]
    parts += [f"**Flow**: {one['flow']}\n**Effort**: {one['effort']}", "\n".join([f"Parent: #{epic}", *blocked]),
              f"<!-- plan-task:{epic}:{one['id']} -->"]
    return "\n\n".join(parts) + "\n"


def issues(root, base, epic):
    body = _lf(_issue(base, epic)["body"])
    plan, where = marked(body), f"#{epic}"
    if plan is None:
        file = _file_merged(root, epic)
        if not file:
            in_hand = _file_in_hand(root, epic)
            raise Not(f"{in_hand[0]} is not on the default branch: its pull request is merged first, and it is fetched" if in_hand
                      else f"there is no plan in #{epic} or in specs/{epic}-*/plan.md on the default branch")
        where, plan = file[0], marked(file[1])
    made = _checked(plan, where)
    if where == f"#{epic}" and digest(plan) not in _SEAL.findall(body):
        raise Not("the plan has no seal for its present text: it is reviewed and sealed first")
    found = _marked_issues(base, epic, rf"<!-- plan-task:{epic}:(\S+) -->")
    numbers, lines, notes, items, created = {}, [], [], {}, 0
    for one in made:
        row = found.get(one["id"])
        new = row is None
        if new:
            labels = [f"flow:{one['flow']}"] + ([f"effort:{one['effort']}"] if one["effort"] in ("high", "low") else [])
            row = github.api("POST", f"{base}/issues", {"title": f"{one['id']}: {one['title']}",
                                                        "body": _issue_text(epic, one, numbers), "labels": labels})
            created += 1
        number = numbers[one["id"]] = row["number"]
        _link(base, epic, "sub_issues", "sub_issue_id", row, f"parent link of #{number}", notes)
        for name in one["depends"]:
            _link(base, number, "dependencies/blocked_by", "issue_id", found[name], f"blocked-by link of #{number}", notes)
        found[one["id"]] = row
        lines.append(f"TASK {one['id']} #{number} {'created' if new else 'exists'}")
        items[number] = f"{one['id']} {one['title']}"
    _rewrite(base, epic, lambda now: _list(base, now, items))
    lines.append(f"PLAN_TASKS {created} created, {len(made) - created} existing, {len(made)} total")
    lines.append("PLAN_TASKS_LIST " + " ".join(f"#{number}" for number in items))
    return "\n".join(lines + notes)


# The end of the epic


def _comments(base, epic):
    login = github.own()
    return [one for one in github.pages(f"{base}/issues/{epic}/comments") if github.trusted(one, login)]


def _claims(comments, epic):
    """Each claim of the end of the epic: its comment, the total it is for, the issue, and whether it ended."""
    found = []
    for comment in comments:
        mark = _CLAIM.match(comment["body"])
        if mark and int(mark[1]) == epic:
            found.append({"comment": comment, "total": int(mark[2]), "issue": int(mark[3]), "ended": bool(mark[4])})
    return found


def _holder(claims, total, reopened):
    """Who holds the end for this total: the first that claimed it. An ended claim goes on to hold it, so that a late
    hand-off finds it; on an epic that was reopened it holds nothing."""
    return min((one for one in claims if one["total"] == total and not (one["ended"] and reopened)),
               key=lambda one: one["comment"]["id"], default=None)


def _reopened(data):
    return data["state"] != "closed" and data.get("state_reason") == "reopened"


def _since(comments, claim):
    """The comments of the round that the claim began: an earlier end of a reopened epic counts nothing in it."""
    return [one for one in comments if one["id"] > claim["comment"]["id"]]


def _end(base, claim):
    body = _CLAIM.sub(lambda mark: f"<!-- epic-closing:{mark[1]}:{mark[2]}:{mark[3]}:ended -->", claim["comment"]["body"])
    github.api("PATCH", f"{base}/issues/comments/{claim['comment']['id']}", {"body": body})


def _result_mark(epic, total, outcome):
    return f"<!-- epic-result:{epic}:{total}:{outcome} -->"


def _rest(base, epic, total):
    return _marked_issues(base, epic, rf"<!-- (epic-left:{epic}:{total}) -->").get(f"epic-left:{epic}:{total}")


def _begun(base, epic, total, comments):
    """Which outcome was begun for this total: `close`, `left` or None."""
    for outcome in ("close", "left"):
        if any(_result_mark(epic, total, outcome) in one["body"] for one in comments):
            return outcome
    return "left" if _rest(base, epic, total) else None


def _merged(base, numbers, more):
    """The merged pull requests that name one of these issues, from their timelines, and those named beside."""
    found = set(more)
    for number in numbers:
        for event in github.pages(f"{base}/issues/{number}/timeline"):
            source = (event.get("source") or {}).get("issue") or {}
            if event.get("event") == "cross-referenced" and (source.get("pull_request") or {}).get("merged_at"):
                found.add(source["number"])
    return ", ".join(f"#{number}" for number in sorted(found)) or "none found"


def _named(claim):
    """The pull requests that stand in a claim beside its mark."""
    return [int(number) for number in re.findall(r"#(\d+)", claim["comment"]["body"].partition("\n")[2])]


def _epic_of(base, issue):
    try:
        return github.api("GET", f"{base}/issues/{issue}/parent")["number"]
    except github.Refused as error:
        if error.status != 404:
            raise
    found = re.search(r"^Parent: #(\d+)\s*$", _lf(_issue(base, issue)["body"]), re.M)
    return int(found[1]) if found else None


def _commands(epic, issue, begun):
    close = f"    epic close {epic} --issue {issue} --result <file>"
    left = f"    epic left {epic} --issue {issue} --result <file> --title <title> --body <file>"
    return [close, left] if begun is None else [close if begun == "close" else left]


def _acceptance(body):
    """The lines that the end of the epic is checked by: its section `Acceptance`, outside the plan."""
    outside = re.sub(rf"^{START}.*?^{END}", "", body, flags=re.M | re.S)
    lines = milestones.section(outside.split("\n"), "Acceptance")
    said = "\n".join(lines or []).strip()
    return said or "(the epic has no section Acceptance: check what its text asks for, and the acceptance lines of the plan)"


def progress(root, base, issue, prs):
    epic = _epic_of(base, issue)
    if not epic:
        return f"#{issue} has no epic: nothing to do"
    data = _issue(base, epic)
    body = _lf(data["body"])
    if not re.search(rf"^{STATUS} plan: done", body, re.M):
        return f"epic #{epic} has no finished plan: nothing to do"
    comments = _comments(base, epic)
    claims = _claims(comments, epic)
    reopened = _reopened(data)
    mine = [one for one in claims if one["issue"] == issue and not one["ended"]]
    if data["state"] == "closed":
        for claim in mine:
            _end(base, claim)
        return f"epic #{epic} is closed: nothing to do"
    for claim in mine:
        total = claim["total"]
        if _holder(claims, total, reopened) is not claim:
            _end(base, claim)
            continue
        begun = _begun(base, epic, total, _since(comments, claim))
        said = f"the end was begun with `epic {begun}`: go on with it" if begun else "the end of the epic is yours to make"
        return "\n".join([f"epic #{epic}: {said}. Acceptance lines:", "", _acceptance(body), "",
                          f"Merged pull requests: {_merged(base, _listed(body), _named(claim))}", "",
                          *_commands(epic, issue, begun)])
    if not _listed(body):
        return f"epic #{epic} has no list of its issues: nothing to do"
    counted = []

    def change(now):
        numbers = list(_listed(now))
        counted[:] = [_closed(base, numbers), numbers]
        return _status(now, counted[0], len(numbers))

    _rewrite(base, epic, change)
    closed, numbers = counted
    total = len(numbers)
    line = f"epic #{epic}: milestones: {closed}/{total}"
    if closed < total:
        return line
    holder = _holder(claims, total, reopened)
    if holder is None:
        # On a reopened epic another may have ended it since the text was read: then its ended claim holds nothing.
        if _issue(base, epic)["state"] == "closed":
            return f"epic #{epic} is closed: nothing to do"
        named = "\nPull requests: " + ", ".join(f"#{pr}" for pr in prs) if prs else ""
        github.api("POST", f"{base}/issues/{epic}/comments", {"body": f"<!-- epic-closing:{epic}:{total}:{issue} -->{named}"})
        claims = _claims(_comments(base, epic), epic)
        holder = _holder(claims, total, reopened)
        for lost in claims:
            if lost["issue"] == issue and lost["total"] == total and not lost["ended"] and lost is not holder:
                _end(base, lost)
    if holder is None or holder["issue"] != issue or holder["ended"]:
        return f"another hand-off closes this epic: #{epic}"
    return "\n".join([f"{line}. All are closed, and the end of the epic is yours to make.",
                      "Check each of these lines against the default branch:", "", _acceptance(body), "",
                      f"Merged pull requests: {_merged(base, numbers, _named(holder) + list(prs))}", "",
                      "When every line holds, the first; else the second, with what is left:", *_commands(epic, issue, None)])


def _claimed(base, epic, issue):
    """The open claim that the issue holds, the comments since it, and the epic's text; Not without it."""
    data = _issue(base, epic)
    comments = _comments(base, epic)
    claims = _claims(comments, epic)
    for claim in claims:
        if claim["issue"] == issue and not claim["ended"] and _holder(claims, claim["total"], _reopened(data)) is claim:
            return claim, _since(comments, claim), _lf(data["body"])
    raise Not(f"there is no open claim of #{issue} on epic #{epic}: call `epic progress {issue}` first")


def _result(base, epic, total, outcome, comments, parts):
    """Comment the result once."""
    mark = _result_mark(epic, total, outcome)
    if not any(mark in one["body"] for one in comments):
        github.api("POST", f"{base}/issues/{epic}/comments", {"body": "\n\n".join([mark, *parts]) + "\n"})


def close(root, base, epic, issue, result):
    text = Path(result).read_text(encoding="utf-8").strip()
    claim, comments, body = _claimed(base, epic, issue)
    total = claim["total"]
    if _begun(base, epic, total, comments) == "left":
        raise Not("a further issue was begun for what is left: go on with epic left")
    merged = _merged(base, _listed(body), _named(claim))
    _result(base, epic, total, "close", comments, [text, f"Merged pull requests: {merged}"])
    if _issue(base, epic)["state"] != "closed":
        github.api("PATCH", f"{base}/issues/{epic}", {"state": "closed", "state_reason": "completed"})
    _end(base, claim)
    return f"epic #{epic} is closed"


def left(root, base, epic, issue, result, title, rest):
    text = Path(result).read_text(encoding="utf-8").strip()
    wanted = Path(rest).read_text(encoding="utf-8").strip()
    claim, comments, body = _claimed(base, epic, issue)
    total = claim["total"]
    if any(_result_mark(epic, total, "close") in one["body"] for one in comments):
        raise Not("the result that closes the epic is written: go on with epic close")
    row = _rest(base, epic, total)
    if row is None:
        made = f"{wanted}\n\nParent: #{epic}\n\n<!-- epic-left:{epic}:{total} -->\n"
        row = github.api("POST", f"{base}/issues", {"title": title, "body": made})
    number, notes = row["number"], []
    _link(base, epic, "sub_issues", "sub_issue_id", row, f"parent link of #{number}", notes)
    _rewrite(base, epic, lambda now: _list(base, now, {**dict.fromkeys(_listed(now), ""), number: row["title"]}))
    merged = _merged(base, _listed(body), _named(claim))
    _result(base, epic, total, "left", comments, [text, f"Not every acceptance line holds: what is left is #{number}.",
                                                  f"Merged pull requests: {merged}"])
    _end(base, claim)
    return "\n".join([f"#{number} is filed for what is left, and epic #{epic} stays open. Name it in `remaining` of your report."]
                     + notes)
