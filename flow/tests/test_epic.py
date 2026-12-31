"""`micold-flow epic` (contracts/helpers.md): an epic's plan, one issue for each milestone, the status line and the end of
the epic. A stand-in takes the place of `gh api`; it can be stopped at any write, before or after GitHub took it."""

import contextlib
import io
import json
import re
import tempfile
import unittest
import urllib.parse
from pathlib import Path
from unittest import mock

from micold_flow import github
from micold_flow.cli import main

from .runner.stand import git, repository
from .support import project, write

REPO, EPIC = "acme/a", 50
BEFORE, BEHIND = "As a user I want a cart.\n\n## Acceptance\n\n- A cart can be paid\n- A payment can be undone\n", "\n## Notes\n\nKeep it small.\n"
PARTS = ("Goal", "Scope", "Out of scope", "Dependency order", "Risks", "Decisions", "Milestones")


def milestone(number, **more):
    return {"id": f"M{number}", "title": f"Part {number}", "goal": f"Part {number} is there.", "acceptance": [f"It does {number}"],
            "tests": [f"test_{number}"], "flow": "feature", "effort": "default", "depends": [f"M{number - 1}"] if number > 1 else [],
            "task": None, **more}


def section(milestones=None, drop=None, rows=None, sections=None):
    """A plan section in the form of today's `schema.sh render plan`."""
    milestones = [milestone(1), milestone(2)] if milestones is None else milestones
    bullets = lambda values: "\n".join("- " + value for value in values) if values else "None."
    table = ["| ID | Milestone | Flow, effort | Depends on | Task |", "|---|---|---|---|---|"]
    table += ["| %s | %s | %s, %s | %s | %s |" % (m["id"], m["title"], m["flow"], m["effort"], ", ".join(m["depends"]) or "-",
                                                 m["task"] or "-") for m in (milestones if rows is None else rows)]
    parts = {"Goal": "A cart that can be paid.", "Scope": bullets(["the cart"]), "Out of scope": bullets([]),
             "Dependency order": "M1, then M2.", "Risks": bullets([]), "Decisions": bullets(["REST, as the repository does"]),
             "Milestones": "\n".join(table)}
    made = ["<!-- plan:start -->", "## Plan"] + [f"### {name}\n\n{body}" for name, body in parts.items() if name != drop]
    made += ["#### %s %s\n\n%s\n\n**Acceptance**\n%s\n\n**Tests**\n%s" % (
        m["id"], m["title"], m["goal"], bullets(m["acceptance"]), bullets(m["tests"]))
        for m in (milestones if sections is None else sections)]
    return "\n\n".join(made + ["<!-- plan:end -->"]) + "\n"


def epic_text(plan=None):
    return BEFORE + "\n" + (section() if plan is None else plan) + BEHIND


class Stop(Exception):
    pass


class Fake:
    """Issues, sub-issues, blocked-by links, comments and timelines behind `gh api`."""

    def __init__(self, body=None):
        self.issues, self.subs, self.blocked, self.comments, self.timeline = {}, {}, {}, {}, {}
        self.add(EPIC, "Cart", epic_text() if body is None else body, labels=["flow:plan"])
        # Every write that GitHub took.
        self.writes = []
        # Stop at the write of this number (0 is the first), before or after GitHub took it.
        self.stop_at, self.taken = None, False
        self.attempts = 0
        # Run once before the next write with this word in its path: another run that comes between.
        self.between = {}

    def add(self, number, title, body, state="open", labels=(), login="worker", association="OWNER"):
        self.issues[number] = {"number": number, "id": number * 1000, "title": title, "body": body, "state": state,
                               "labels": [{"name": one} for one in labels], "created_at": "2026-01-01T00:00:00Z",
                               "user": {"login": login, "type": "User"}, "author_association": association}
        return self.issues[number]

    def close(self, number):
        self.issues[number]["state"] = "closed"

    def reopen(self, number):
        self.issues[number].update(state="open", state_reason="reopened")

    def merged(self, issue, pr):
        self.timeline.setdefault(issue, []).append(
            {"event": "cross-referenced", "source": {"issue": {"number": pr, "pull_request": {"merged_at": "2026-01-02T00:00:00Z"}}}})

    def comment(self, number, body, login="worker", association="OWNER"):
        ids = [one["id"] for rows in self.comments.values() for one in rows]
        made = {"id": max(ids, default=0) + 1, "body": body, "user": {"login": login, "type": "User"}, "author_association": association}
        self.comments.setdefault(number, []).append(made)
        return made

    def said(self, number=EPIC):
        return [one["body"] for one in self.comments.get(number, [])]

    def state(self):
        """What GitHub holds, to compare two runs by."""
        return json.loads(json.dumps([self.issues, self.subs, self.blocked, self.comments], sort_keys=True))

    def gh(self, arguments, given):
        method, path = arguments[2], arguments[3]
        path, _, query = path.partition("?")
        asked = dict(urllib.parse.parse_qsl(query))
        if method == "GET":
            return self.answer(method, path, asked, {})
        hook = next((word for word in self.between if word in path), None)
        if hook:
            self.between.pop(hook)()
        number, self.attempts = self.attempts, self.attempts + 1
        if self.stop_at == number and not self.taken:
            return self.wrong(500, "Server Error")
        answer = self.answer(method, path, asked, json.loads(given) if given else {})
        if answer[0] == 0:
            self.writes.append((method, path))
        if self.stop_at == number:
            return self.wrong(500, "Server Error")
        return answer

    def answer(self, method, path, asked, body):
        if path == "user":
            return self.says({"login": "worker"})
        parts = path.split("/")
        assert parts[:4] == ["repos", "acme", "a", "issues"], path
        rest = parts[4:]
        if not rest:
            if method == "POST":
                number = max(self.issues) + 1
                return self.says(self.add(number, body["title"], body["body"], labels=body.get("labels", [])))
            assert asked["state"] == "all" and asked["since"], asked
            return self.page(list(self.issues.values()), asked)
        if rest[0] == "comments":
            found = next(one for rows in self.comments.values() for one in rows if one["id"] == int(rest[1]))
            found["body"] = body["body"]
            return self.says(found)
        number = int(rest[0])
        if number not in self.issues:
            return self.wrong(404, "Not Found")
        kind = "/".join(rest[1:])
        if not kind:
            if method == "PATCH":
                self.issues[number].update({key: value for key, value in body.items() if key in ("body", "state", "state_reason")})
            return self.says(self.issues[number])
        if kind == "comments":
            return self.says(self.comment(number, body["body"])) if method == "POST" else self.page(self.comments.get(number, []), asked)
        if kind == "parent":
            parent = next((epic for epic, rows in self.subs.items() if number in rows), None)
            return self.says(self.issues[parent]) if parent else self.wrong(404, "Not Found")
        if kind == "timeline":
            return self.page(self.timeline.get(number, []), asked)
        links = {"sub_issues": (self.subs, "sub_issue_id"), "dependencies/blocked_by": (self.blocked, "issue_id")}
        held, key = links[kind]
        if method == "POST":
            other = body[key] // 1000
            if other in held.get(number, []):
                return self.wrong(422, "Validation Failed")
            held.setdefault(number, []).append(other)
            return self.says(self.issues[number])
        return self.page([self.issues[one] for one in held.get(number, [])], asked)

    def page(self, rows, asked):
        page, size = int(asked["page"]), int(asked["per_page"])
        return self.says(rows[(page - 1) * size:page * size])

    @staticmethod
    def says(value):
        return 0, json.dumps(value), ""

    @staticmethod
    def wrong(status, message):
        return 1, json.dumps({"message": message}), f"gh: {message} (HTTP {status})"


class Case(unittest.TestCase):
    def setUp(self):
        self.root = project(self, {})
        self.use(Fake())

    def use(self, fake):
        self.fake = fake
        patch = mock.patch.object(github, "_gh", fake.gh)
        patch.start()
        self.addCleanup(patch.stop)

    def call(self, *arguments):
        out, errors = io.BytesIO(), io.StringIO()
        stdout = io.TextIOWrapper(out, encoding="utf-8", write_through=True)
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(errors):
            code = main(["epic", *map(str, arguments), "--root", str(self.root), "--repo", REPO])
        return code, out.getvalue().decode() + errors.getvalue()

    def ran(self, *arguments):
        code, said = self.call(*arguments)
        self.assertEqual(code, 0, said)
        return said

    def refused(self, needle, *arguments, code=1):
        writes = list(self.fake.writes)
        got, said = self.call(*arguments)
        self.assertEqual(got, code, said)
        self.assertIn(needle, said)
        self.assertEqual(self.fake.writes, writes, "nothing is written")

    def digest(self):
        return re.search(r"^digest: ([0-9a-f]{64})$", self.ran("read", EPIC), re.M)[1]

    def sealed(self):
        self.ran("seal", EPIC, "--reviewed", self.digest())

    def body(self, number=EPIC):
        return self.fake.issues[number]["body"]

    def set_plan(self, plan):
        """The plan section of the epic, with all around it as it is."""
        self.fake.issues[EPIC]["body"] = re.sub(r"<!-- plan:start -->.*<!-- plan:end -->\n", lambda _: plan, self.body(), flags=re.S)

    def tasks(self):
        return sorted(number for number in self.fake.issues if number > EPIC)


class Check(Case):
    def test_a_plan_of_today_s_form_holds(self):
        self.assertIn("2 milestones", self.ran("check", EPIC))
        self.assertEqual(self.fake.writes, [])

    def test_line_ends_of_the_web_page_hold_too(self):
        self.fake.issues[EPIC]["body"] = epic_text().replace("\n", "\r\n")
        self.ran("check", EPIC)

    def test_twelve_milestones_hold_and_thirteen_do_not(self):
        self.set_plan(section([milestone(n) for n in range(1, 13)]))
        self.ran("check", EPIC)
        self.set_plan(section([milestone(n) for n in range(1, 14)]))
        self.refused("13 milestones, more than 12", "check", EPIC)

    def test_each_fault_is_named(self):
        both = [milestone(1), milestone(2)]
        with_second = lambda **more: section([milestone(1), milestone(2, **more)])
        cases = [(section(drop=part), f'no part "{part}"') for part in PARTS]
        cases += [
            ("", "there is no plan"),
            (section([]), "no milestone"),
            (with_second(goal=""), "M2: no goal"),
            (with_second(acceptance=[]), "M2: no acceptance"),
            (with_second(tests=[]), "M2: no tests"),
            (with_second(flow="feat"), 'M2: unknown flow "feat"'),
            (with_second(flow="plan"), "M2: a milestone is never a plan"),
            (with_second(effort="huge"), 'M2: unknown effort "huge"'),
            (with_second(depends=["M3"]), "M2: depends on M3, which is no earlier milestone"),
            (section([milestone(1, depends=["M2"]), milestone(2)]), "M1: depends on M2, which is no earlier milestone"),
            (section([milestone(1), milestone(1, title="Again")]), "M1: the id is used twice"),
            (section(both, sections=both[:1]), "M2 is in the table and has no section"),
            (section(both, rows=both[:1]), "M2 has a section and is not in the table"),
            (section(both, sections=[both[0], milestone(2, title="Other")]), "M2: the table and the section name it differently"),
        ]
        for plan, needle in cases:
            with self.subTest(needle=needle):
                self.fake.issues[EPIC]["body"] = epic_text(plan)
                self.refused(needle, "check", EPIC)

    def test_no_line_of_acceptance_or_tests_is_dropped(self):
        written = "- It does 1\nand wraps\n* starred\n+ plussed\n2) numbered\n3. dotted"
        self.set_plan(section([milestone(1)]).replace("- It does 1", written))
        self.sealed()
        self.ran("issues", EPIC)
        said = self.body(self.tasks()[0])
        for line in ("It does 1 and wraps", "starred", "plussed", "numbered", "dotted"):
            self.assertIn(f"\n- {line}\n", said)

    def test_a_rule_or_a_comment_between_two_parts_is_no_line_of_acceptance(self):
        written = "- It does 1\n\n---\n<!-- a note\nof two lines -->\n* * *\n- It does 2 <!-- and why -->"
        self.set_plan(section([milestone(1)]).replace("- It does 1", written))
        self.sealed()
        self.ran("issues", EPIC)
        said = self.body(self.tasks()[0])
        self.assertIn("## Acceptance\n\n- It does 1\n- It does 2\n- Tests: test_1\n", said)

    def test_a_comment_mark_in_code_is_text(self):
        written = "- It writes `<!--` first\n- It does 2 <!-- why -->\n- It writes `-->` last"
        self.set_plan(section([milestone(1)]).replace("- It does 1", written))
        self.sealed()
        self.ran("issues", EPIC)
        said = self.body(self.tasks()[0])
        self.assertIn("## Acceptance\n\n- It writes `<!--` first\n- It does 2\n- It writes `-->` last\n", said)

    def test_a_lone_backtick_does_not_keep_a_later_comment(self):
        written = "- It does 1 with a lone ` tick\n<!-- why -->\n- It does `2`"
        self.set_plan(section([milestone(1)]).replace("- It does 1", written))
        self.sealed()
        self.ran("issues", EPIC)
        said = self.body(self.tasks()[0])
        self.assertIn("## Acceptance\n\n- It does 1 with a lone ` tick\n- It does `2`\n", said)

    def test_every_fault_stands_in_one_answer(self):
        self.set_plan(section([milestone(1, goal="", tests=[])]))
        code, said = self.call("check", EPIC)
        self.assertEqual(code, 1)
        self.assertIn("M1: no goal", said)
        self.assertIn("M1: no tests", said)

    def test_no_answer_of_github_is_code_2(self):
        with mock.patch.object(github, "_gh", lambda *_: Fake.wrong(502, "Bad Gateway")):
            code, said = self.call("check", EPIC)
        self.assertEqual(code, 2, said)


class Seal(Case):
    def test_read_gives_the_digest_and_the_plan_of_one_reading(self):
        said = self.ran("read", EPIC)
        self.assertIn(section().strip().split("<!-- plan:start -->")[1].split("<!-- plan:end -->")[0].strip(), said)
        self.assertNotIn("Keep it small", said)

    def test_the_digest_leaves_out_task_cells_and_line_ends_alone(self):
        before = self.digest()
        self.set_plan(section([milestone(1, task="#61"), milestone(2, task="#62")]))
        self.assertEqual(self.digest(), before)
        self.fake.issues[EPIC]["body"] = self.body().replace("\n", "  \r\n")
        self.assertEqual(self.digest(), before)
        self.fake.issues[EPIC]["body"] = self.body().replace("Part 2 is there", "Part 2 is here")
        self.assertNotEqual(self.digest(), before)

    def test_the_digest_keeps_a_task_column_of_another_table(self):
        self.set_plan(section().replace("### Risks\n\nNone.", "### Risks\n\n| Risk | Task |\n|---|---|\n| slow | T1 |"))
        before = self.digest()
        self.fake.issues[EPIC]["body"] = self.body().replace("| T1 |", "| T2 |")
        self.assertNotEqual(self.digest(), before)

    def test_seal_writes_the_mark_behind_the_section_and_nothing_else(self):
        digest, before = self.digest(), self.body()
        self.ran("seal", EPIC, "--reviewed", digest)
        mark = f"<!-- plan:reviewed {digest} -->\n"
        self.assertEqual(self.body(), before.replace("<!-- plan:end -->\n", "<!-- plan:end -->\n" + mark))
        writes = list(self.fake.writes)
        self.ran("seal", EPIC, "--reviewed", digest)
        self.assertEqual(self.fake.writes, writes)

    def test_a_new_seal_takes_the_place_of_the_earlier_one(self):
        self.sealed()
        self.set_plan(section([milestone(1)]))
        self.sealed()
        self.assertEqual(self.body().count("<!-- plan:reviewed"), 1)
        self.assertIn(self.digest(), self.body())

    def test_a_text_changed_after_the_review_is_not_sealed(self):
        digest = self.digest()
        self.fake.issues[EPIC]["body"] = self.body().replace("It does 2", "It does 3")
        self.refused("the plan changed after it was reviewed: review it again", "seal", EPIC, "--reviewed", digest)

    def test_a_text_changed_while_the_seal_is_written_is_not_blessed(self):
        digest = self.digest()
        real = self.fake.gh

        def changed_on_the_way(arguments, given):
            if arguments[2] == "PATCH":
                self.fake.issues[EPIC]["body"] = self.body().replace("It does 2", "It does 3")
                return Fake.says(self.fake.issues[EPIC])
            return real(arguments, given)

        with mock.patch.object(github, "_gh", changed_on_the_way):
            code, said = self.call("seal", EPIC, "--reviewed", digest)
        self.assertEqual(code, 1, said)
        self.assertIn("review it again", said)

    def test_a_plan_with_a_fault_is_not_sealed(self):
        self.set_plan(section([milestone(1, tests=[])]))
        self.refused("M1: no tests", "seal", EPIC, "--reviewed", self.digest())

    def test_a_plan_in_the_issue_needs_the_digest_that_was_reviewed(self):
        self.refused("--reviewed", "seal", EPIC, code=2)


class PlanFile(Case):
    PATH = f"specs/{EPIC}-cart/plan.md"

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name) / "work"
        repository(self.root, {})
        write(self.root, {self.PATH: "# Plan: cart\n\n" + section()})
        self.use(Fake(BEFORE))

    def merge(self):
        git(self.root, "add", "-A")
        git(self.root, "commit", "-q", "-m", "plan")
        git(self.root, "update-ref", "refs/remotes/origin/main", "HEAD")

    def test_read_names_the_file_in_place_of_digest_and_plan(self):
        said = self.ran("read", EPIC)
        self.assertEqual(said.strip(), self.PATH)

    def test_seal_checks_alone_and_writes_nothing(self):
        self.ran("check", EPIC)
        self.ran("seal", EPIC)
        self.assertEqual(self.fake.writes, [])
        write(self.root, {self.PATH: section([milestone(1, goal="")])})
        self.refused("M1: no goal", "seal", EPIC)

    def test_issues_wait_for_the_merge(self):
        self.refused("is not on the default branch", "issues", EPIC)
        self.merge()
        self.ran("issues", EPIC)
        self.assertEqual(len(self.tasks()), 2)
        self.assertIn("plan: done, milestones: 0/2", self.body())

    def test_issues_are_of_the_merged_file_not_of_the_one_in_hand(self):
        self.merge()
        write(self.root, {self.PATH: section([milestone(1), milestone(2), milestone(3)])})
        self.ran("issues", EPIC)
        self.assertEqual(len(self.tasks()), 2)

    def test_a_merged_plan_with_a_fault_makes_no_issue(self):
        write(self.root, {self.PATH: section([milestone(1, tests=[])])})
        self.merge()
        self.refused("M1: no tests", "issues", EPIC)


    def test_two_merged_plans_are_named_and_neither_is_taken(self):
        write(self.root, {f"specs/{EPIC}-other/plan.md": section([milestone(1)])})
        self.merge()
        self.refused("more than one plan", "issues", EPIC)


class Issues(Case):
    def test_one_issue_for_each_milestone_with_labels_parent_and_dependencies(self):
        self.set_plan(section([milestone(1, flow="chore", effort="low"), milestone(2, effort="medium")]))
        self.sealed()
        said = self.ran("issues", EPIC)
        first, second = self.tasks()
        self.assertIn(f"TASK M1 #{first} created", said)
        self.assertIn("PLAN_TASKS 2 created, 0 existing, 2 total", said)
        self.assertIn(f"PLAN_TASKS_LIST #{first} #{second}", said)
        self.assertEqual(self.fake.issues[first]["title"], "M1: Part 1")
        self.assertEqual([one["name"] for one in self.fake.issues[first]["labels"]], ["flow:chore", "effort:low"])
        self.assertEqual([one["name"] for one in self.fake.issues[second]["labels"]], ["flow:feature"])
        for text in ("Part 2 is there.", "It does 2", "Tests: test_2", f"Parent: #{EPIC}", f"Blocked by: #{first} (M1)",
                     f"<!-- plan-task:{EPIC}:M2 -->"):
            self.assertIn(text, self.body(second))
        self.assertEqual(self.fake.subs[EPIC], [first, second])
        self.assertEqual(self.fake.blocked, {second: [first]})

    def test_the_epic_lists_them_stays_open_and_keeps_its_text(self):
        self.sealed()
        before = self.body()
        self.ran("issues", EPIC)
        first, second = self.tasks()
        self.assertTrue(self.body().startswith(before.rstrip("\n")), self.body())
        self.assertIn(f"<!-- plan:tasks:start -->\n- [ ] #{first} M1 Part 1\n- [ ] #{second} M2 Part 2\n<!-- plan:tasks:end -->", self.body())
        self.assertIn("<!-- plan:status --> plan: done, milestones: 0/2", self.body())
        self.assertEqual(self.fake.issues[EPIC]["state"], "open")

    def test_run_again_nothing_is_made_twice(self):
        self.sealed()
        self.ran("issues", EPIC)
        before, writes = self.fake.state(), list(self.fake.writes)
        said = self.ran("issues", EPIC)
        self.assertIn("PLAN_TASKS 0 created, 2 existing, 2 total", said)
        self.assertEqual((self.fake.state(), self.fake.writes), (before, writes))

    def test_stopped_at_each_write_and_run_again_it_ends_as_one_run_does(self):
        self.sealed()
        self.ran("issues", EPIC)
        whole, count = self.fake.state(), len(self.fake.writes) - 1
        self.assertGreaterEqual(count, 5)
        for at in range(count):
            for taken in (False, True):
                with self.subTest(at=at, taken=taken):
                    self.use(Fake())
                    self.sealed()
                    self.fake.stop_at, self.fake.taken = self.fake.attempts + at, taken
                    code, said = self.call("issues", EPIC)
                    self.assertEqual(code, 2, said)
                    self.fake.stop_at = None
                    self.ran("issues", EPIC)
                    self.assertEqual(self.fake.state(), whole)

    def test_a_plan_without_a_seal_makes_no_issue(self):
        self.refused("no seal", "issues", EPIC)

    def test_a_text_changed_after_the_seal_makes_no_issue(self):
        self.sealed()
        self.fake.issues[EPIC]["body"] = self.body().replace("It does 2", "It does 3")
        self.refused("no seal", "issues", EPIC)

    def test_task_cells_written_by_a_run_without_the_board_keep_the_seal(self):
        self.sealed()
        self.set_plan(section([milestone(1, task="#90"), milestone(2)]))
        self.ran("issues", EPIC)

    def test_a_changed_plan_adds_what_is_missing_and_keeps_the_list(self):
        self.sealed()
        self.ran("issues", EPIC)
        first, second = self.tasks()
        self.fake.close(first)
        self.fake.issues[EPIC]["body"] = self.body().replace(f"- [ ] #{first}", f"- [x] #{first}")
        self.set_plan(section([milestone(1), milestone(2), milestone(3)]))
        self.sealed()
        said = self.ran("issues", EPIC)
        third = self.tasks()[-1]
        self.assertIn("PLAN_TASKS 1 created, 2 existing, 3 total", said)
        self.assertIn(f"- [x] #{first} M1 Part 1\n- [ ] #{second} M2 Part 2\n- [ ] #{third} M3 Part 3\n", self.body())
        self.assertIn("milestones: 1/3", self.body())

    def test_an_issue_is_found_by_its_marker_wherever_it_is(self):
        # Made by a run that stopped before the parent link, and one that is linked and older than the epic's list.
        self.sealed()
        self.fake.add(70, "M1: Part 1", f"x\n\n<!-- plan-task:{EPIC}:M1 -->\n")
        said = self.ran("issues", EPIC)
        self.assertIn("TASK M1 #70 exists", said)
        self.assertIn(70, self.fake.subs[EPIC])

    def test_a_stranger_s_issue_with_the_marker_counts_nothing(self):
        self.sealed()
        self.fake.add(70, "mine", f"<!-- plan-task:{EPIC}:M1 -->\n", login="stranger", association="NONE")
        self.assertIn("2 created", self.ran("issues", EPIC))

    def test_a_link_that_github_refuses_does_not_stop_the_others(self):
        real = self.fake.gh
        self.sealed()

        def no_links(arguments, given):
            if arguments[2] == "POST" and "dependencies" in arguments[3]:
                return Fake.wrong(422, "Validation Failed")
            return real(arguments, given)

        with mock.patch.object(github, "_gh", no_links):
            said = self.ran("issues", EPIC)
        self.assertIn("blocked-by link", said)
        self.assertIn("2 created", said)


class Ended(Case):
    """An epic whose two issues exist: `progress`, `close` and `left`."""

    def setUp(self):
        super().setUp()
        self.planned()

    def planned(self):
        self.sealed()
        self.ran("issues", EPIC)
        self.first, self.second = self.tasks()
        self.fake.merged(self.first, 81)
        self.fake.merged(self.second, 82)

    def finish(self):
        self.fake.close(self.first)
        self.fake.close(self.second)

    def files(self):
        write(self.root, {"result.md": "Both lines hold.\n", "rest.md": "The refund is missing.\n"})
        return str(self.root / "result.md"), str(self.root / "rest.md")

    def close_call(self, issue=None):
        return ["close", EPIC, "--issue", issue or self.second, "--result", self.files()[0]]

    def left_call(self, issue=None):
        result, rest = self.files()
        return ["left", EPIC, "--issue", issue or self.second, "--result", result, "--title", "Undo a payment", "--body", rest]

    def claims(self):
        return [body.split("\n")[0] for body in self.fake.said() if "epic-closing" in body]

    def test_one_of_two_closed_writes_the_status_line_and_nothing_else(self):
        self.fake.close(self.first)
        before = self.body()
        said = self.ran("progress", self.first)
        self.assertIn("milestones: 1/2", said)
        self.assertEqual(self.body(), before.replace("milestones: 0/2", "milestones: 1/2"))
        self.assertEqual(self.fake.said(), [])

    def test_the_epic_is_found_by_the_parent_line_too(self):
        self.fake.subs.clear()
        self.fake.close(self.first)
        self.assertIn("milestones: 1/2", self.ran("progress", self.first))

    def test_no_epic_no_finished_plan_and_a_closed_epic_change_nothing(self):
        self.fake.add(99, "alone", "No parent.")
        writes = list(self.fake.writes)
        self.assertIn("no epic", self.ran("progress", 99))
        self.fake.close(self.first)
        body = self.body()
        self.fake.issues[EPIC]["body"] = body.replace("plan: done", "plan: open")
        self.assertIn("no finished plan", self.ran("progress", self.first))
        self.fake.issues[EPIC]["body"] = body
        self.fake.close(EPIC)
        self.assertIn("closed", self.ran("progress", self.first))
        self.assertEqual(self.fake.writes, writes)

    def test_all_closed_claims_the_end_and_prints_the_acceptance_lines(self):
        self.finish()
        said = self.ran("progress", self.second, "--pr", 83)
        self.assertEqual(self.claims(), [f"<!-- epic-closing:{EPIC}:2:{self.second} -->"])
        for needle in ("A cart can be paid", "A payment can be undone", f"epic close {EPIC} --issue {self.second}",
                       f"epic left {EPIC} --issue {self.second}", "milestones: 2/2", "#81, #82, #83"):
            self.assertIn(needle, said)
        writes = list(self.fake.writes)
        self.assertIn(f"epic close {EPIC}", self.ran("progress", self.second))
        self.assertEqual(self.fake.writes, writes)

    def test_close_comments_the_result_closes_the_epic_and_ends_the_claim(self):
        self.finish()
        self.ran("progress", self.second, "--pr", 83)
        self.ran(*self.close_call())
        result = self.fake.said()[-1]
        self.assertIn(f"<!-- epic-result:{EPIC}:2:close -->", result)
        self.assertIn("Both lines hold.", result)
        self.assertIn("#81, #82, #83", result)
        self.assertEqual(self.fake.issues[EPIC]["state"], "closed")
        self.assertEqual(self.claims(), [f"<!-- epic-closing:{EPIC}:2:{self.second}:ended -->"])
        self.refused("no open claim", *self.close_call())
        self.assertIn("closed", self.ran("progress", self.second))

    def test_without_the_claim_nothing_is_closed_or_filed(self):
        self.finish()
        self.refused("no open claim", *self.close_call())
        self.refused("no open claim", *self.left_call())
        self.ran("progress", self.second)
        self.refused("no open claim", *self.close_call(self.first))

    def test_a_stranger_s_claim_and_result_count_nothing(self):
        self.finish()
        self.fake.comment(EPIC, f"<!-- epic-closing:{EPIC}:2:{self.first} -->", "stranger", "NONE")
        self.fake.comment(EPIC, f"<!-- epic-result:{EPIC}:2:close -->", "stranger", "NONE")
        self.ran("progress", self.second)
        self.ran(*self.close_call())
        self.assertIn("Both lines hold.", self.fake.said()[-1])

    def test_the_other_of_two_hand_offs_leaves_the_end_to_the_one_that_holds_it(self):
        self.finish()
        self.ran("progress", self.first)
        writes = list(self.fake.writes)
        self.assertIn("another hand-off closes this epic", self.ran("progress", self.second))
        self.assertEqual(self.fake.writes, writes)
        self.ran(*self.close_call(self.first))
        self.assertIn("closed", self.ran("progress", self.second))
        self.assertEqual(sum("epic-result" in body for body in self.fake.said()), 1)

    def test_two_that_claim_at_the_same_moment_give_one_holder(self):
        self.finish()
        claim = f"<!-- epic-closing:{EPIC}:2:{self.first} -->"
        self.fake.between[f"{EPIC}/comments"] = lambda: self.fake.comment(EPIC, claim)
        self.assertIn("another hand-off closes this epic", self.ran("progress", self.second))
        self.assertIn("another hand-off closes this epic", self.ran("progress", self.second))
        self.assertIn(f"epic close {EPIC} --issue {self.first}", self.ran("progress", self.first))
        self.refused("no open claim", *self.close_call())
        self.assertIn(f"<!-- epic-closing:{EPIC}:2:{self.second}:ended -->", self.claims())

    def test_a_late_hand_off_finds_the_ended_claim_and_stops(self):
        self.finish()
        self.ran("progress", self.first)
        real = self.fake.gh
        ran = []

        def late(arguments, given):
            # The second counted before the first closed the epic: it sees it open.
            if arguments[2] == "GET" and arguments[3] == f"repos/{REPO}/issues/{EPIC}" and ran:
                code, out, errors = real(arguments, given)
                return code, out.replace('"state": "closed"', '"state": "open"'), errors
            return real(arguments, given)

        self.ran(*self.close_call(self.first))
        ran.append(True)
        writes = list(self.fake.writes)
        with mock.patch.object(github, "_gh", late):
            self.assertIn("another hand-off closes this epic", self.ran("progress", self.second))
            # The one that closed it, run again with the same stale reading, is not told to close it once more.
            self.assertIn("another hand-off closes this epic", self.ran("progress", self.first))
        self.assertEqual(self.fake.writes, writes)

    def test_a_reopened_epic_is_ended_anew(self):
        for again, outcome in (("second", self.close_call), ("first", self.left_call)):
            with self.subTest(again=again):
                self.use(Fake())
                self.planned()
                self.finish()
                self.ran("progress", self.second)
                self.ran(*self.close_call())
                self.fake.reopen(EPIC)
                issue = getattr(self, again)
                self.assertIn(f"epic left {EPIC} --issue {issue}", self.ran("progress", issue))
                self.assertIn(f"epic close {EPIC} --issue {issue}", self.ran("progress", issue))
                self.ran(*outcome(issue))
                self.assertEqual(sum("epic-result" in body for body in self.fake.said()), 2)
                self.assertEqual(self.fake.issues[EPIC]["state"], "closed" if again == "second" else "open")

    def test_a_reopened_epic_that_another_has_just_closed_is_not_claimed(self):
        self.finish()
        self.ran("progress", self.first)
        self.ran(*self.close_call(self.first))
        self.fake.issues[EPIC]["state_reason"] = "reopened"
        real, stale = self.fake.gh, [True]

        def late(arguments, given):
            code, out, errors = real(arguments, given)
            if arguments[2] == "GET" and arguments[3] == f"repos/{REPO}/issues/{EPIC}" and stale:
                stale.clear()
                out = out.replace('"state": "closed"', '"state": "open"')
            return code, out, errors

        writes = list(self.fake.writes)
        with mock.patch.object(github, "_gh", late):
            self.assertIn("closed", self.ran("progress", self.second))
        self.assertEqual(self.fake.writes, writes)

    def test_a_lost_claim_does_not_block_the_end_after_left(self):
        self.finish()
        # Both claimed, and the run of the second stopped before it ended its lost claim.
        for issue in (self.first, self.second):
            self.fake.comment(EPIC, f"<!-- epic-closing:{EPIC}:2:{issue} -->")
        self.ran(*self.left_call(self.first))
        rest = self.tasks()[-1]
        self.fake.close(rest)
        said = self.ran("progress", self.second)
        self.assertIn(f"epic close {EPIC} --issue {self.second}", said)
        self.assertIn("milestones: 3/3", said)

    def test_the_count_is_of_the_list_as_it_is_written(self):
        self.fake.close(self.first)
        self.fake.add(70, "more", "x")
        real, once = self.fake.gh, [True]

        def grows(arguments, given):
            answer = real(arguments, given)
            if arguments[2] == "GET" and arguments[3] == f"repos/{REPO}/issues/{EPIC}" and once:
                once.clear()
                self.fake.issues[EPIC]["body"] = self.body().replace("<!-- plan:tasks:end", "- [ ] #70 more\n<!-- plan:tasks:end")
            return answer

        with mock.patch.object(github, "_gh", grows):
            self.assertIn("milestones: 1/3", self.ran("progress", self.first))
        self.assertIn("milestones: 1/3", self.body())

    def test_left_files_the_rest_as_a_further_issue_and_leaves_the_epic_open(self):
        self.finish()
        self.ran("progress", self.second)
        self.ran(*self.left_call())
        rest = self.tasks()[-1]
        self.assertEqual(self.fake.issues[rest]["title"], "Undo a payment")
        for needle in ("The refund is missing.", f"Parent: #{EPIC}", f"<!-- epic-left:{EPIC}:2 -->"):
            self.assertIn(needle, self.body(rest))
        self.assertIn(rest, self.fake.subs[EPIC])
        self.assertIn(f"- [ ] #{rest} Undo a payment\n<!-- plan:tasks:end -->", self.body())
        self.assertIn("milestones: 2/3", self.body())
        result = self.fake.said()[-1]
        for needle in (f"<!-- epic-result:{EPIC}:2:left -->", "Both lines hold.", "#81, #82", f"#{rest}"):
            self.assertIn(needle, result)
        self.assertEqual(self.fake.issues[EPIC]["state"], "open")
        self.assertEqual(self.claims(), [f"<!-- epic-closing:{EPIC}:2:{self.second}:ended -->"])
        # The rest is the last issue of a new total: it claims anew and closes the epic.
        self.fake.close(rest)
        self.assertIn("milestones: 3/3", self.ran("progress", rest))
        self.ran(*self.close_call(rest))
        self.assertEqual(self.fake.issues[EPIC]["state"], "closed")

    def test_the_outcome_that_was_begun_stays(self):
        for begun, other, needle in ((self.close_call, self.left_call, "go on with epic close"),
                                     (self.left_call, self.close_call, "go on with epic left")):
            with self.subTest(needle=needle):
                self.use(Fake())
                self.planned()
                self.finish()
                self.ran("progress", self.second)
                # Stopped after the first write of the outcome.
                self.fake.stop_at, self.fake.taken = self.fake.attempts, True
                self.assertEqual(self.call(*begun())[0], 2)
                self.fake.stop_at = None
                self.refused(needle, *other())
                self.assertIn(needle.removeprefix("go on with ") + " ", self.ran("progress", self.second))

    def hand_off(self, outcome):
        """What a hand-off does: `progress`, then the outcome that its answer asks for."""
        code, said = self.call("progress", self.second)
        if code or f"epic close {EPIC}" not in said and f"epic left {EPIC}" not in said:
            return code, said
        return self.call(*outcome())

    def test_close_and_left_stopped_at_each_write_end_as_one_run_does(self):
        for name, outcome, least in (("close", self.close_call, 4), ("left", self.left_call, 6)):
            self.use(Fake())
            self.planned()
            self.finish()
            start = self.fake.attempts
            self.assertEqual(self.hand_off(outcome)[0], 0)
            whole, count = self.fake.state(), self.fake.attempts - start
            self.assertGreaterEqual(count, least, name)
            for at in range(count):
                for taken in (False, True):
                    with self.subTest(name=name, at=at, taken=taken):
                        self.use(Fake())
                        self.planned()
                        self.finish()
                        self.fake.stop_at, self.fake.taken = self.fake.attempts + at, taken
                        self.assertEqual(self.hand_off(outcome)[0], 2)
                        self.fake.stop_at = None
                        code, said = self.hand_off(outcome)
                        self.assertEqual(code, 0, said)
                        self.assertEqual(self.fake.state(), whole)

    def test_a_closed_epic_with_an_open_claim_ends_the_claim(self):
        self.finish()
        self.ran("progress", self.second)
        self.fake.close(EPIC)
        self.assertIn("closed", self.ran("progress", self.second))
        self.assertEqual(self.claims(), [f"<!-- epic-closing:{EPIC}:2:{self.second}:ended -->"])


if __name__ == "__main__":
    unittest.main()
