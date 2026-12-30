"""What counts as an attempt, and when the flow stops or goes back (contracts/runner.md, *Rules it applies*)."""

import os
import unittest

from micold_flow import runner

from ..support import RUBRIC
from .stand import Stand, flow, git

STOP = "stop: ask your coordinator"
CHECK = '[actions.check]\nreplace = { run = "exit $(cat ../../code)" }\n'


class Commands(unittest.TestCase):
    def checking(self, code):
        stand = Stand(self, flow(CHECK))
        self.ends(stand, code)
        stand.to("check/1")
        return stand

    def ends(self, stand, code):
        (stand.root / "code").write_text(str(code), encoding="utf-8")

    def test_exit_0_and_1(self):
        stand = self.checking(1)
        code, answer = stand.call("run", "check/1")
        self.assertEqual((code, answer.split("\n")[0]), (1, "failed: check/1"))
        self.ends(stand, 0)
        self.assertEqual(stand.next(), "check/1")
        self.assertEqual(stand.call("run", "check/1")[0], 0)
        self.assertEqual(stand.next(), "review/1")

    def test_exit_2_and_others_stop_at_once(self):
        for code in ["2", "127", "77", "0; kill -9 $$"]:
            stand = self.checking(code)
            if "kill" in code:
                stand = Stand(self, flow('[actions.check]\nreplace = { run = "kill -9 $$" }\n'))
                stand.to("check/1")
            found, answer = stand.call("run", "check/1")
            self.assertEqual((found, answer.split("\n")[0]), (2, STOP), code)
            self.assertIn("check/1", answer)
            self.assertEqual(stand.says("next"), STOP)

    def test_the_end_of_the_output(self):
        stand = Stand(self, flow("[actions.check]\nreplace = { run = \"seq 1 100000; echo last >&2; exit 2\" }\n"))
        stand.to("check/1")
        answer = stand.call("run", "check/1")[1]
        self.assertIn("\n100000\nlast\n", answer)
        self.assertLess(len(answer), 20000)

    def test_the_third_failure(self):
        stand = Stand(self, flow('[actions.check]\nreplace = { run = "echo it broke here; exit 1" }\n'))
        stand.to("check/1")
        for _ in range(2):
            self.assertEqual(stand.call("run", "check/1")[0], 1)
            self.assertEqual(stand.next(), "check/1")
        code, answer = stand.call("run", "check/1")
        self.assertEqual((code, answer.split("\n")[0]), (2, STOP))
        for answer in [answer, stand.call("next")[1]]:
            self.assertEqual(answer.split("\n")[0], STOP)
            for text in ["after 3 attempts", "\nit broke here\n"]:
                self.assertIn(text, answer)

    def test_the_answer_of_the_coordinator(self):
        stand = self.checking(2)
        stand.call("run", "check/1")
        with self.assertRaises(runner.Misuse):
            stand.call("run", "check/1")
        stand.call("answered")
        self.ends(stand, 1)
        for _ in range(2):
            self.assertEqual(stand.next(), "check/1")
            self.assertEqual(stand.call("run", "check/1")[0], 1)
        self.assertEqual(stand.next(), "check/1")
        self.assertEqual(stand.says("run", "check/1"), STOP)


class Reviews(unittest.TestCase):
    def reviewing(self, more=()):
        stand = Stand(self, more=more)
        stand.to("review/1")
        return stand

    def test_a_verdict_needs_a_begin(self):
        stand = self.reviewing()
        with self.assertRaises(runner.Misuse):
            stand.call("verdict", "review/1", "clean")
        stand.call("begin", "review/1")
        stand.launch = "two"
        with self.assertRaises(runner.Misuse):
            stand.call("verdict", "review/1", "clean")

    def test_changes_and_a_fresh_review_of_the_new_commit(self):
        stand = self.reviewing()
        stand.call("begin", "review/1")
        code, answer = stand.call("verdict", "review/1", "changes")
        self.assertEqual((code, answer.split("\n")[0]), (0, "failed: review/1"))
        stand.commit()
        self.assertEqual(stand.next(), "review/1")
        stand.call("begin", "review/1")
        self.assertEqual(stand.call("verdict", "review/1", "clean")[0], 0)
        self.assertEqual(stand.next(), "open-pr/1")

    def test_what_a_review_may_not_change(self):
        def file(stand, name="README.md", label="shop"):
            (stand.trees[label] / name).write_text("changed\n", encoding="utf-8")

        def ignored(stand):
            (stand.work / ".git/info").mkdir(exist_ok=True)
            (stand.work / ".git/info/exclude").write_text("*.log\n", encoding="utf-8")
            file(stand, "a.log")

        for name, change, verdict in [
            ("file", file, "failed"), ("new file", lambda stand: file(stand, "new"), "failed"), ("commit", lambda stand: stand.commit(), "failed"),
            ("commit away", lambda stand: git(stand.work, "reset", "-q", "--hard", "HEAD~1"), "failed"),
            ("other worktree", lambda stand: file(stand, label="site"), "failed"),
            ("bit", lambda stand: (stand.work / "README.md").chmod(0o755), "failed"),
            ("ignored", ignored, "passed"), ("nothing", lambda stand: None, "passed"),
        ]:
            with self.subTest(name):
                stand = Stand(self, more=["site"])
                stand.to("build/1")
                stand.commit()
                stand.to("review/1")
                stand.call("begin", "review/1")
                change(stand)
                self.assertEqual(stand.says("verdict", "review/1", "clean"), f"{verdict}: review/1")
                self.assertEqual(stand.read_journal()["attempts"].get("review/1", 0), int(verdict == "failed"))

    def test_a_file_that_was_changed_before_and_is_changed_again(self):
        stand = self.reviewing()
        (stand.work / "new").write_text("one", encoding="utf-8")
        stand.call("begin", "review/1")
        (stand.work / "new").write_text("two", encoding="utf-8")
        self.assertEqual(stand.says("verdict", "review/1", "clean"), "failed: review/1")

    def test_three_times_changes(self):
        stand = self.reviewing()
        for answer in ["failed: review/1", "failed: review/1", STOP]:
            self.assertEqual(stand.next(), "review/1")
            stand.call("begin", "review/1")
            self.assertEqual(stand.says("verdict", "review/1", "changes"), answer)


class SameCommit(unittest.TestCase):
    """The pull request is opened with the commit that passed `check` and `review`."""

    ALL = '[actions.check]\nreplace = { run = "true" }\n[actions.review]\nafter = [{ run = "true" }]\n[actions.open-pr]\nbefore = [{ run = "true" }]\n'

    def test_a_new_commit_goes_back_to_check(self):
        stand = Stand(self, flow(self.ALL))
        stand.to("open-pr/2")
        stand.commit()
        self.assertEqual(stand.passes("open-pr/2")[0], ["check/1", "review/1", "review/2"])
        self.assertEqual(stand.read_journal()["attempts"], {"check/1": 1, "review/1": 1, "review/2": 1})

    def test_in_another_worktree_too(self):
        stand = Stand(self, flow(self.ALL), more=["site"])
        stand.to("open-pr/1")
        stand.commit(label="site")
        self.assertEqual(stand.next(), "check/1")

    def test_a_file_that_is_not_committed(self):
        stand = Stand(self, flow(self.ALL))
        stand.to("open-pr/1")
        (stand.work / "left.txt").write_text("x", encoding="utf-8")
        answer = stand.call("next")[1]
        self.assertTrue(answer.startswith("step check/1 "), answer)
        self.assertIn("left.txt", answer)

    def test_the_third_time(self):
        stand = Stand(self, flow(self.ALL))
        for _ in range(2):
            stand.to("open-pr/2")
            stand.commit()
        stand.to("open-pr/2")
        stand.commit()
        code, answer = stand.call("next")
        self.assertEqual((code, answer.split("\n")[0]), (2, STOP))
        self.assertIn("check/1", answer)
        # One answer is for all steps that went back together.
        stand.call("answered")
        stand.to("open-pr/2")
        stand.commit()
        self.assertEqual(stand.next(), "check/1")

    def test_a_file_whose_name_is_not_utf_8(self):
        stand = Stand(self)
        stand.to("review/1")
        open(os.path.join(os.fsencode(stand.work), b"\xff"), "wb").close()
        self.assertIn("review/1", stand.call("next")[1].encode("utf-8").decode())

    def test_a_step_after_the_review_that_always_commits(self):
        stand = Stand(self, flow('[actions.review]\nafter = [{ run = "date +%N >> log; git add log; git commit -qm log" }]\n'))
        git(stand.work, "config", "user.name", "a")
        git(stand.work, "config", "user.email", "a@example.org")
        stand.to("review/1")
        self.assertEqual(stand.passes()[1], STOP)

    def test_the_correction_of_a_failure_is_not_counted_twice(self):
        stand = Stand(self, flow(self.ALL))
        stand.to("review/1")
        stand.call("begin", "review/1")
        stand.call("verdict", "review/1", "changes")
        stand.commit()
        self.assertEqual(stand.passes("open-pr/2")[0], ["check/1", "review/1", "review/2", "open-pr/1"])
        self.assertEqual(stand.read_journal()["attempts"], {"review/1": 1})

    def test_the_correction_after_a_stop_is_not_counted_either(self):
        stand = Stand(self, flow('''
[actions.check]
replace = { run = "true" }
[actions.review]
before = [{ run = "exit $(cat ../../code)" }]
'''))
        (stand.root / "code").write_text("2", encoding="utf-8")
        stand.to("review/1")
        self.assertEqual(stand.says("run", "review/1"), STOP)
        (stand.root / "code").write_text("0", encoding="utf-8")
        stand.commit()
        stand.call("answered")
        self.assertEqual(stand.passes("open-pr/1")[0], ["check/1", "review/1", "review/2"])
        self.assertEqual(stand.read_journal()["attempts"], {})

    def test_the_pull_request_is_reported_for_the_commit_that_passed(self):
        stand = Stand(self, more=["site"])
        stand.to("open-pr/1")
        stand.passes()
        for reason in [None, "red"]:
            if reason:
                stand.call("returned", reason)
                stand.to(f"on-{reason}/1")
                stand.commit()
                stand.passes()
            answer = stand.call("next")[1]
            self.assertTrue(answer.startswith("wait: report the pull request\nPush each branch first"), answer)
            for label in ["shop", "site"]:
                self.assertIn(f"{stand.trees[label]}, commit {stand.head(label)}", answer)

    def test_what_passed_for_this_commit_is_not_done_again(self):
        stand = Stand(self, flow(self.ALL))
        stand.to("review/1")
        stand.call("begin", "review/1")
        stand.call("verdict", "review/1", "changes")
        self.assertEqual(stand.passes("open-pr/2")[0], ["review/1", "review/2", "open-pr/1"])

    def test_a_condition_that_the_new_commit_meets(self):
        stand = Stand(self, flow('[actions.review]\nafter = [{ run = "true", paths = ["docs/*"] }]\n'))
        stand.to("open-pr/1")
        stand.commit("docs/a.md")
        self.assertEqual(stand.passes("open-pr/1")[0], ["review/1", "review/2"])


class Returned(unittest.TestCase):
    def test_each_reason(self):
        for reason in ["red", "changes", "conflict"]:
            stand = Stand(self, flow('[actions.check]\nreplace = { run = "true" }\n'))
            stand.to("open-pr/1")
            stand.passes()
            stand.call("returned", reason)
            self.assertEqual(stand.next(), f"on-{reason}/1")
            stand.commit()
            self.assertEqual(stand.passes(), ([f"on-{reason}/1", "check/1", "review/1"], "wait: report the pull request"))

    def test_new_counts(self):
        stand = Stand(self)
        stand.to("review/1")
        for _ in range(2):
            stand.call("next")
            stand.call("begin", "review/1")
            stand.call("verdict", "review/1", "changes")
        stand.passes()
        stand.call("returned", "changes")
        stand.to("review/1")
        self.assertEqual(stand.read_journal()["attempts"], {})

    def test_a_reason_nobody_knows(self):
        with self.assertRaises(runner.Misuse):
            Stand(self).call("returned", "blue")


class Reported(unittest.TestCase):
    def test_a_step_that_is_not_done(self):
        stand = Stand(self)
        stand.to("build/1")
        for answer in ["failed: build/1", "failed: build/1", STOP]:
            self.assertEqual(stand.next(), "build/1")
            self.assertEqual(stand.says("failed", "build/1", "no", "compiler"), answer)
        self.assertIn("no compiler", stand.call("next")[1])

    def test_a_task_that_is_not_ready(self):
        stand = Stand(self)
        for _ in range(4):
            self.assertEqual(stand.next(), "ready/1")
            self.assertEqual(stand.says("failed", "ready/1", "no goal"), "wait: report that the task is not ready")

    def test_a_task_that_another_kind_of_step_finds_not_ready(self):
        waits = "wait: report that the task is not ready"
        stand = Stand(self, flow('[actions.ready]\nreplace = { run = "echo no goal; exit 1" }\n'))
        for _ in range(4):
            self.assertEqual(stand.next(), "ready/1")
            code, answer = stand.call("run", "ready/1")
            self.assertEqual((code, answer.split("\n")[0]), (1, waits))
            self.assertIn("\nno goal\n", answer)
        stand = Stand(self, flow('[actions.ready]\nreplace = { step = "mine" }\n', ("mine", RUBRIC)))
        for _ in range(4):
            self.assertEqual(stand.next(), "ready/1")
            stand.call("begin", "ready/1")
            self.assertEqual(stand.says("verdict", "ready/1", "changes"), waits)
        self.assertEqual(stand.read_journal()["attempts"], {})
        # A verdict that does not count says nothing about the task.
        stand.next()
        stand.call("begin", "ready/1")
        stand.commit()
        self.assertEqual(stand.says("verdict", "ready/1", "changes"), "failed: ready/1")

    def test_the_time_limit_of_a_step_that_is_no_command(self):
        files = flow('[actions.review]\nreplace = { step = "mine" }\nafter = [{ step = "ask" }]\n',
                     ("mine", {**RUBRIC, "step.toml": RUBRIC["step.toml"] + "harness.minutes = 5\n"}),
                     ("ask", {"step.toml": 'kind = "prompt"\ninstructions = "a.md"\nharness.minutes = 7\n', "a.md": "x"}))
        for over, answer in [(False, "passed: review/1"), (True, STOP)]:
            stand = Stand(self, files)
            stand.to("review/1")
            with stand.later(100):
                stand.call("begin", "review/1")
            with stand.later(105.1 if over else 104.9):
                self.assertEqual(stand.says("verdict", "review/1", "clean"), answer)
        for call in [["done", "review/2"], ["failed", "review/2", "x"]]:
            stand = Stand(self, files)
            stand.to("review/2")
            with stand.later(7.1):
                self.assertEqual(stand.next(), "review/2")
                code, text = stand.call(*call)
                self.assertEqual((code, "7 minutes" in text), (2, True), text)

    def test_a_new_launch_has_its_own_time(self):
        stand = Stand(self)
        stand.next()
        with stand.later(31):
            stand.launch = "two"
            stand.next()
            self.assertEqual(stand.says("done", "ready/1"), "passed: ready/1")

    def test_a_hand_off_that_is_asked_for_again_has_its_time_again(self):
        """The runtime asks again after 30 minutes, in the same session as a rule (#3060 FR-031)."""
        for late in [False, True]:
            with self.subTest(late=late):
                stand = Stand(self, flow('[actions.hand-off]\nbefore = [{ run = "true" }]\n'))
                stand.to("open-pr/1")
                stand.passes()
                stand.call("at", "done")
                self.assertEqual(stand.passes("hand-off/2")[0], ["hand-off/1"])
                with stand.later(31):
                    if late:
                        self.assertEqual(stand.says("done", "hand-off/2"), STOP)
                    self.assertEqual(stand.says("at", "done"), "at: done")
                    self.assertEqual(stand.next(), "hand-off/2", "what passed is not asked for again")
                    self.assertEqual(stand.says("done", "hand-off/2"), "passed: hand-off/2")

    def test_a_stop_for_another_reason_stays_when_the_hand_off_is_asked_for_again(self):
        stand = Stand(self, flow('[actions.hand-off]\nbefore = [{ run = "exit 2" }]\n'))
        stand.to("open-pr/1")
        stand.passes()
        stand.call("at", "done")
        self.assertEqual(stand.next(), "hand-off/1")
        stand.call("run", "hand-off/1")
        stand.call("at", "done")
        self.assertEqual(stand.next(), STOP)

    def test_the_report(self):
        stand = Stand(self, flow(
            '[actions.check]\nreplace = { run = "exit $(cat ../../code)" }\n[actions.review-plan]\nskip = "plans are short"\n'
            '[actions.review]\nafter = [{ run = "true", paths = ["docs/*"] }]\n'))
        (stand.root / "code").write_text("1", encoding="utf-8")
        stand.to("check/1")
        stand.call("run", "check/1")
        (stand.root / "code").write_text("0", encoding="utf-8")
        stand.passes()
        code, answer = stand.call("report")
        self.assertEqual(code, 0)
        lines = answer.split("\n")
        found = [lines.index(line) for line in [
            "- ready/1 ready: passed", "- review-plan: skipped, plans are short", "- check/1 exit $(cat ../../code): failed, it ended with 1",
            f"- check/1 exit $(cat ../../code): passed for {stand.head()[:12]}", f"- review/1 review: passed for {stand.head()[:12]}",
            "- review/2 true: did not apply, no changed file matches docs/*", "- open-pr/1 open-pr: passed"]]
        self.assertEqual(found, sorted(found))
        self.assertEqual(len(lines), len(set(lines)), answer)

    def test_a_check_that_nobody_named(self):
        stand = Stand(self)
        stand.to("open-pr/1")
        self.assertIn("- check: nothing to do, the project names no step", stand.call("report")[1])


if __name__ == "__main__":
    unittest.main()
