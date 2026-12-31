"""`micold-flow rerun` (contracts/helpers.md): how often a failed check is run again, and what is written for it. A
stand-in takes the place of `gh api`."""

import contextlib
import io
import json
import unittest
import urllib.parse
from unittest import mock

from micold_flow import github, rerun
from micold_flow.cli import main

from .support import project

PR, REPO = 7, "acme/a"
GO_ON = "<!-- micold-rerun:go-on -->"


class Fake:
    """The pull request, its head's check runs, its comments and the issues, behind `gh api`."""

    def __init__(self):
        self.head = "c1"
        self.runs = [self.run(1, "test")]
        self.comments = []
        # Whose the token is; None for an app's token, which GitHub gives no user.
        self.login = "worker"
        self.issues = {12: {"number": 12, "state": "open"}}
        # What the repeat of a job answers: None takes it, else (status, message).
        self.refuses = None
        self.lists_the_repeat = True
        self.repeats = []

    @staticmethod
    def run(number, name, conclusion="failure", status="completed", app="github-actions"):
        return {"id": number, "name": name, "status": status, "conclusion": conclusion, "app": {"slug": app}}

    def fails_again(self):
        for one in self.runs:
            one.update(status="completed", conclusion="failure")

    def gh(self, arguments, given):
        method, path = arguments[2], arguments[3]
        path, _, query = path.partition("?")
        asked = dict(urllib.parse.parse_qsl(query))
        if path == "user":
            return self.says({"login": self.login}) if self.login else self.wrong(403, "Resource not accessible by integration")
        parts = path.split("/")
        assert parts[:3] == ["repos", "acme", "a"], path
        rest = "/".join(parts[3:])
        body = json.loads(given) if given else {}
        if rest == f"pulls/{PR}":
            return self.says({"number": PR, "state": "open", "head": {"sha": self.head}})
        if rest == f"commits/{self.head}/check-runs":
            found = [one for one in self.runs if one["name"] == asked["check_name"]]
            return self.says({"total_count": len(found), "check_runs": found})
        if rest == f"issues/{PR}/comments":
            if method == "POST":
                number = max((one["id"] for one in self.comments), default=0) + 1
                user = {"login": self.login, "type": "User"} if self.login else {"login": "claude[bot]", "type": "Bot"}
                self.comments.append({"id": number, "body": body["body"], "user": user, "author_association": "NONE"})
                return self.says(self.comments[-1])
            page, size = int(asked["page"]), int(asked["per_page"])
            return self.says(self.comments[(page - 1) * size:page * size])
        if rest.startswith("issues/comments/") and method == "DELETE":
            self.comments = [one for one in self.comments if str(one["id"]) != parts[-1]]
            return 0, "", ""
        if rest.startswith("issues/"):
            found = self.issues.get(int(parts[-1]))
            return self.says(found) if found else self.wrong(404, "Not Found")
        if rest.startswith("actions/jobs/") and method == "POST":
            if self.refuses:
                return self.wrong(*self.refuses)
            self.repeats.append(int(parts[-2]))
            old = next(one for one in self.runs if one["id"] == self.repeats[-1])
            if self.lists_the_repeat:
                self.runs.append(self.run(old["id"] + 100, old["name"], None, "queued"))
            return self.says({})
        raise AssertionError(f"{method} {path}")

    @staticmethod
    def says(value):
        return 0, json.dumps(value), ""

    @staticmethod
    def wrong(status, message):
        return 1, json.dumps({"message": message}), f"gh: {message} (HTTP {status})"


class Rerun(unittest.TestCase):
    def setUp(self):
        self.fake = Fake()
        self.root = project(self, {"ci/known.yaml": "- test: a\n  issue: 12\n"})
        for patch in (mock.patch.object(github, "_gh", self.fake.gh), mock.patch.object(rerun, "WAIT", 0.05),
                      mock.patch.object(rerun, "INTERVAL", 0.01)):
            patch.start()
            self.addCleanup(patch.stop)

    def call(self, kind="ci", *more, check="test", evidence="runner lost the connection", repo=REPO):
        arguments = ["rerun", str(PR), "--root", str(self.root), "--check", check, "--class", kind, "--evidence", evidence]
        arguments += (["--repo", repo] if repo else []) + list(more)
        out, errors = io.BytesIO(), io.StringIO()
        stdout = io.TextIOWrapper(out, encoding="utf-8", write_through=True)
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(errors):
            code = main(arguments)
        return code, out.getvalue().decode() + errors.getvalue()

    def ran(self, kind="ci", *more, **given):
        code, said = self.call(kind, *more, **given)
        self.assertEqual(code, 0, said)
        self.assertIn("report the pull request again", said)
        self.fake.fails_again()
        return said

    def refused(self, needle, kind="ci", *more, **given):
        repeats, comments = list(self.fake.repeats), list(self.fake.comments)
        code, said = self.call(kind, *more, **given)
        self.assertEqual(code, 1, said)
        self.assertIn(needle, said)
        self.assertEqual(self.fake.repeats, repeats, "nothing is run again")
        self.assertEqual(self.fake.comments, comments, "nothing is counted")

    def test_ci_trouble_is_run_again_twice_then_the_coordinator_is_asked(self):
        first = self.ran()
        self.assertIn("1 of 2", first)
        self.assertIn("2 of 2", self.ran())
        self.refused("ask your coordinator")
        self.assertEqual(self.fake.repeats, [1, 101])

    def test_a_known_flaky_check_is_run_again_once_then_it_is_code(self):
        self.ran("flaky", "--issue", "12")
        self.refused("treat it as code", "flaky", "--issue", "12")

    def test_the_count_is_for_each_check_and_commit(self):
        self.fake.runs.append(self.fake.run(2, "lint"))
        self.ran("flaky", "--issue", "12")
        self.ran("flaky", "--issue", "12", check="lint")
        self.fake.head = "c2"
        self.ran("flaky", "--issue", "12")

    def test_the_comment_has_the_class_the_evidence_and_which_repeat_it_is(self):
        self.ran(evidence="error: connection reset")
        (comment,) = self.fake.comments
        self.assertTrue(comment["body"].startswith("<!-- micold-rerun:test:c1:ci -->\n"), comment["body"])
        for word in ("CI trouble", "error: connection reset", "1 of 2"):
            self.assertIn(word, comment["body"])

    def test_a_marker_quoted_in_another_comment_counts_nothing(self):
        self.fake.comments.append({"id": 1, "body": "It wrote <!-- micold-rerun:test:c1:flaky -->"})
        self.ran("flaky", "--issue", "12")

    @staticmethod
    def by(body, login, association="NONE", kind="User", number=1):
        return {"id": number, "body": body, "user": {"login": login, "type": kind}, "author_association": association}

    def test_a_stranger_uses_up_no_repeat_and_starts_none_anew(self):
        mark = "<!-- micold-rerun:test:c1:ci -->"
        self.fake.comments = [self.by(mark, "stranger", number=1), self.by(mark, "stranger", "CONTRIBUTOR", number=2)]
        self.assertIn("1 of 2", self.ran())
        self.assertIn("2 of 2", self.ran())
        self.fake.comments.append(self.by(GO_ON, "stranger", number=9))
        self.refused("ask your coordinator")

    def test_the_repeats_of_those_who_belong_to_the_repository_count(self):
        mark = "<!-- micold-rerun:test:c1:flaky -->"
        for association in ["OWNER", "MEMBER", "COLLABORATOR"]:
            with self.subTest(association=association):
                self.fake.comments = [self.by(mark, "another", association)]
                self.refused("treat it as code", "flaky", "--issue", "12")

    def test_the_tokens_own_comments_count_whatever_its_association(self):
        self.fake.comments = [self.by("<!-- micold-rerun:test:c1:flaky -->", "worker")]
        self.refused("treat it as code", "flaky", "--issue", "12")

    def test_an_apps_token_counts_the_comments_of_apps(self):
        self.fake.login = None
        self.ran("flaky", "--issue", "12")
        self.refused("treat it as code", "flaky", "--issue", "12")

    def test_comments_are_read_page_by_page(self):
        self.fake.comments = [{"id": number, "body": "a remark"} for number in range(1, 101)]
        self.ran("flaky", "--issue", "12")
        self.refused("treat it as code", "flaky", "--issue", "12")

    def test_after_the_owner_let_the_task_go_on_ci_repeats_start_anew(self):
        self.ran("flaky", "--issue", "12")
        self.ran()
        self.ran()
        # A call that was cut off after the mark is made again: the mark is not written twice.
        self.fake.refuses = (403, "Resource not accessible by personal access token")
        self.assertEqual(self.call("ci", "--go-on")[0], 1)
        self.fake.refuses = None
        self.assertIn("1 of 2", self.ran("ci", "--go-on"))
        self.assertEqual(sum(one["body"].startswith(GO_ON) for one in self.fake.comments), 1)
        self.refused("treat it as code", "flaky", "--issue", "12")

    def test_go_on_below_the_limit_starts_anew_too(self):
        self.ran()
        self.ran("ci", "--go-on")
        self.ran()
        self.refused("ask your coordinator")

    def test_go_on_without_an_earlier_repeat_writes_no_mark(self):
        self.ran("ci", "--go-on")
        self.assertEqual(len(self.fake.comments), 1)

    def test_a_check_that_did_not_fail_is_not_run_again(self):
        for status, conclusion in (("completed", "success"), ("queued", None), ("completed", "skipped")):
            self.fake.runs = [self.fake.run(1, "test", conclusion, status)]
            self.refused("did not fail")
        self.fake.runs = [self.fake.run(1, "test"), self.fake.run(5, "test", "success")]
        self.refused("did not fail")

    def test_a_check_that_the_head_does_not_have(self):
        self.refused('no check "nope"', check="nope")

    def test_every_kind_of_failure_can_be_run_again(self):
        for number, conclusion in enumerate(("timed_out", "cancelled", "startup_failure")):
            self.fake.head = f"h{number}"
            self.fake.runs = [self.fake.run(1, "test", conclusion)]
            self.ran()

    def test_a_check_that_is_no_actions_job_cannot_be_repeated(self):
        self.fake.runs = [self.fake.run(1, "test", app="other-ci")]
        self.refused("ask your coordinator")

    def test_a_token_that_may_not_run_a_job_again_counts_nothing(self):
        self.fake.refuses = (403, "Resource not accessible by personal access token")
        for _ in range(3):
            self.refused("ask your coordinator")
        self.fake.refuses = None
        self.assertIn("1 of 2", self.ran())

    def test_a_github_that_does_not_answer_is_not_a_refusal(self):
        for status, message in ((502, "Bad Gateway"), (429, "Too Many Requests"), (403, "API rate limit exceeded")):
            self.fake.refuses = (status, message)
            self.fake.head, self.fake.comments = f"h{status}", []
            code, said = self.call()
            self.assertEqual(code, 2, said)
            self.assertIn(message, said)
            # Nobody knows whether the job is running: the repeat counts.
            self.assertEqual(len(self.fake.comments), 1)

    def test_a_newer_run_that_is_not_listed_yet(self):
        self.fake.lists_the_repeat = False
        code, said = self.call()
        self.assertEqual(code, 0, said)
        for word in ("report the pull request again", "not listed yet", "no other repeat"):
            self.assertIn(word, said)

    def test_flaky_needs_an_open_issue_or_a_record_line(self):
        self.refused("--issue", "flaky")
        self.refused("--issue", "flaky", evidence="it looks unrelated: ci/known.yaml")
        self.refused("--issue", "flaky", evidence="ci/known.yaml:9 has it")
        self.refused("--issue", "flaky", evidence="../elsewhere.yaml:1 has it")
        self.refused("#99", "flaky", "--issue", "99")
        self.fake.issues[13] = {"number": 13, "state": "closed"}
        self.refused("#13", "flaky", "--issue", "13")
        self.fake.issues[14] = {"number": 14, "state": "open", "pull_request": {}}
        self.refused("#14", "flaky", "--issue", "14")
        self.ran("flaky", evidence="named in ci/known.yaml:1")

    def test_the_repository_is_that_of_origin(self):
        for url in ("https://github.com/acme/a.git", "git@github.com:acme/a.git", "ssh://git@github.com/acme/a",
                    "https://x-access-token:secret@github.example.com/acme/a"):
            self.assertEqual(github.repository_of(url), REPO, url)
        for url in ("/srv/hub/a.git", "file:///srv/hub/a.git", "../a", ""):
            self.assertIsNone(github.repository_of(url), url)

    def test_without_a_repository_it_is_misuse(self):
        code, said = self.call(repo=None)
        self.assertEqual(code, 2, said)
        self.assertIn("--repo", said)
        code, said = self.call(repo="just-a-name")
        self.assertEqual(code, 2, said)


if __name__ == "__main__":
    unittest.main()
