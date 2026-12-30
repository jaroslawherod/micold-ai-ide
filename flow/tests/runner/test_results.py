"""What the journal keeps of each step for the runtime (specs/3061-visible-steps/contracts/steps.md, *Journal*).

`tests/steps/` has one journal for each kind of result. They were written by hand from the contract; `micold-core` reads the
same ones. A test that fails here means that one of the two is wrong, never that the journal is to be written anew."""

import json
import unittest
from pathlib import Path
from unittest import mock

from micold_flow import process, runner
from micold_flow.worktrees import GitFailed, Worktree

from .stand import Stand, flow, git
from .test_formats import upgraded
from .test_next import PROMPT

STEPS = Path(__file__).resolve().parent.parent / "steps"
NOW = 1_800_000_000
COMMAND = "echo printed by the command; exit $(cat ../../code)"
CONDITIONS = """
[actions.choose-flow]
replace = { step = "choose" }
[actions.check]
before = [
  { run = "true", labels = ["Docs", "guide"] },
  { run = "true", paths = ["docs/**", "*.md"] },
  { run = "true", flow = "bug" },
]
"""


def checking(test, code, runs=1, command=COMMAND, **more):
    """A task whose check ends with `code`, run so often."""
    stand = Stand(test, flow(f'[actions.check]\nreplace = {{ run = "{command}" }}\n'), **more)
    (stand.root / "code").write_text(str(code), encoding="utf-8")
    stand.to("check/1")
    for _ in range(runs):
        stand.call("next")
        stand.call("run", "check/1")
    return stand


def cut_off(test, launch="one"):
    stand = checking(test, 0, runs=0)
    with mock.patch.object(process, "run", side_effect=process.Ended(15)):
        stand.call("run", "check/1")
    stand.launch = launch
    stand.call("next")
    return stand


def reviewing(test, verdict="changes", change=lambda stand: None):
    stand = Stand(test)
    stand.to("review/1")
    stand.call("begin", "review/1")
    change(stand)
    stand.call("verdict", "review/1", verdict)
    return stand


def over_time(test):
    stand = Stand(test)
    stand.to("build/1")
    with stand.later(121):
        stand.call("done", "build/1")
    return stand


def commits_after_it_passed(test):
    stand = checking(test, 0)
    for _ in range(3):
        stand.to("review/1")
        stand.commit()
    stand.call("next")
    return stand


def own_words(test):
    stand = Stand(test)
    stand.to("build/1")
    stand.call("failed", "build/1", "the", "compiler", "is", "missing")
    return stand


def conditions(test):
    stand = Stand(test, flow(CONDITIONS, ("choose", PROMPT)))
    stand.to("review/1")
    return stand


def replaced(test):
    stand = Stand(test, flow('[actions.review]\nreplace = { run = "true", labels = ["quick"] }\n'), labels=["quick"])
    stand.to("open-pr/1")
    return stand


def uncommitted(test):
    stand = checking(test, 0, runs=0)
    (stand.work / "left.txt").write_text("x", encoding="utf-8")
    stand.call("run", "check/1")
    return stand


def under_way(test):
    stand = Stand(test)
    stand.to("review/1")
    return stand


def back_to_plan(test):
    stand = Stand(test, fast_path=True)
    stand.to("build/1")
    stand.call("at", "plan")
    stand.to("build/1")
    return stand


def returned(test):
    stand = checking(test, 0)
    stand.passes()
    stand.call("returned", "red")
    return stand


def before_results(test):
    stand = upgraded(test, 1)
    stand.call("next")
    return stand


KINDS = {
    "passed": lambda test: checking(test, 0),
    "failed-exit": lambda test: checking(test, 1),
    "stopped-third-failure": lambda test: checking(test, 1, runs=3),
    "stopped-could-not-run": lambda test: checking(test, 77),
    "stopped-signal": lambda test: checking(test, 0, command="kill -9 $$"),
    "stopped-time-limit": over_time,
    "failed-cut-off": cut_off,
    "failed-cut-off-with-its-session": lambda test: cut_off(test, "two"),
    "failed-changes": reviewing,
    "failed-review-changed": lambda test: reviewing(test, "clean", lambda stand: stand.commit()),
    "stopped-commit-changed": commits_after_it_passed,
    "failed-own-words": own_words,
    "did-not-apply": conditions,
    "did-not-apply-replaced": replaced,
    "passed-uncommitted": uncommitted,
    "under-way": under_way,
    "back-to-plan": back_to_plan,
    "returned": returned,
    "before-results": before_results,
}


class Kinds(unittest.TestCase):
    maxDiff = None

    def test_each_has_the_journal_that_was_written_for_it(self):
        self.assertEqual(sorted(path.stem for path in STEPS.iterdir()), sorted(KINDS))
        for name, made in KINDS.items():
            with self.subTest(name), mock.patch.object(runner, "clock", lambda: NOW):
                stand = made(self)
                self.assertEqual(stand.read_journal(), json.loads((STEPS / f"{name}.json").read_text(encoding="utf-8")))


class Found(unittest.TestCase):
    """The last clean result for each set of commits."""

    def found(self, stand, step="check/1"):
        return [(one["result"], one["heads"]) for one in stand.read_journal()["results"][step]["found"]]

    def again(self, stand, code=0):
        """The check once more, whatever passed."""
        (stand.root / "code").write_text(str(code), encoding="utf-8")
        journal = stand.read_journal()
        journal.update(marks={}, attempts={}, current=None, stop=None)
        stand.journal.write_text(json.dumps(journal), encoding="utf-8")
        stand.to("check/1")
        stand.call("run", "check/1")

    def test_the_latest_eight_and_the_newest_last(self):
        stand = checking(self, 0)
        heads = [stand.head()]
        for _ in range(8):
            stand.commit()
            self.again(stand)
            heads.append(stand.head())
        self.assertEqual(self.found(stand), [("passed", {"shop": head}) for head in heads[1:]])

    def test_a_clean_failure_after_a_pass_on_the_same_commit(self):
        stand = checking(self, 0)
        first = {"shop": stand.head()}
        stand.commit()
        self.again(stand)
        second = {"shop": stand.head()}
        self.again(stand, code=1)
        self.assertEqual(self.found(stand), [("passed", first), ("failed", second)])

    def test_a_run_beside_an_uncommitted_file_takes_nothing_back(self):
        for code in [0, 1]:
            with self.subTest(code):
                stand = checking(self, 0)
                before = stand.read_journal()["results"]["check/1"]["found"]
                (stand.work / "left.txt").write_text("x", encoding="utf-8")
                self.again(stand, code)
                result = stand.read_journal()["results"]["check/1"]
                self.assertEqual((result["result"], result["clean"], result["found"]), ("failed" if code else "passed", False, before))

    def test_a_failure_whose_commit_git_does_not_tell(self):
        stand = Stand(self)
        stand.to("review/1")
        stand.call("begin", "review/1")
        stand.call("verdict", "review/1", "clean")
        before = stand.read_journal()["results"]["review/1"]["found"]
        journal = stand.read_journal()
        del journal["marks"]["review/1"]
        stand.journal.write_text(json.dumps(journal), encoding="utf-8")
        stand.to("review/1")
        with mock.patch.object(Worktree, "head", side_effect=GitFailed("no")):
            self.assertEqual(stand.says("failed", "review/1", "no", "access"), "failed: review/1")
        result = stand.read_journal()["results"]["review/1"]
        self.assertEqual((result["result"], result["heads"], result["clean"], result["found"]), ("failed", None, False, before))

    def test_each_repository(self):
        stand = checking(self, 0, more=["site"])
        first = {label: stand.head(label) for label in ["shop", "site"]}
        stand.commit(label="site")
        self.again(stand)
        self.assertEqual(self.found(stand), [("passed", first), ("passed", {**first, "site": stand.head("site")})])


class Kept(unittest.TestCase):
    def test_a_reason_of_a_thousand_characters_and_one_more(self):
        for length, cut in [(1000, False), (1001, True)]:
            stand = Stand(self)
            stand.to("build/1")
            stand.call("failed", "build/1", "ż" * length)
            result = stand.read_journal()["results"]["build/1"]
            self.assertEqual((result["reason"], result["cut"]), ("ż" * 1000, cut))
        stand = checking(self, 0)
        stand.passes("review/1")
        stand.call("failed", "review/1", "x" * 1001)
        found = stand.read_journal()["results"]["review/1"]["found"][-1]
        self.assertEqual((found["reason"], found["cut"]), ("x" * 1000, True))

    def test_an_answer_keeps_the_result_and_clears_the_count(self):
        stand = checking(self, 1, runs=3)
        before = stand.read_journal()
        self.assertEqual((before["results"]["check/1"]["result"], before["attempts"]), ("stopped", {"check/1": 3}))
        stand.call("answered")
        after = stand.read_journal()
        self.assertEqual((after["results"], after["attempts"], after["stop"]), (before["results"], {}, None))

    def test_a_new_visit_keeps_the_results(self):
        stand = checking(self, 0)
        stand.passes()
        before = stand.read_journal()["results"]
        stand.call("returned", "changes")
        self.assertEqual(stand.read_journal()["results"], before)
        stand.call("at", "done")
        self.assertEqual(stand.read_journal()["results"], before)

    def test_back_to_plan_is_not_forgotten(self):
        stand = back_to_plan(self)
        self.assertFalse(stand.read_journal()["planning"])
        self.assertTrue(stand.read_journal()["planned"])
        stand.call("at", "todo")
        self.assertTrue(stand.read_journal()["planned"])
        # Off the fast path the plan was never left out.
        stand = Stand(self)
        stand.to("build/1")
        stand.call("at", "plan")
        self.assertFalse(stand.read_journal()["planned"])

    def test_each_change_is_counted_and_the_start_stays(self):
        stand = Stand(self)
        stand.call("next")
        first = stand.read_journal()
        for call in [["next"], ["report"], ["at", "todo"]]:
            stand.call(*call)
        self.assertEqual(stand.read_journal(), first, "none of these changed anything")
        with stand.later(1):
            stand.call("done", "ready/1")
            with self.assertRaises(runner.Misuse):
                stand.call("done", "build/1")
        second = stand.read_journal()
        self.assertEqual((first["changes"], second["changes"], second["began"]), (1, 2, first["began"]))

    def test_nothing_of_the_output_or_of_a_variable_is_in_a_result(self):
        for code in ["1", "77", "0"]:
            with self.subTest(code):
                stand = Stand(self, flow(f'[actions.check]\nreplace = {{ run = "echo mark-of-the-output $MARK; exit {code}" }}\n'))
                environment = stand.environment()
                stand.environment = lambda: {**environment, "MARK": "mark-of-a-variable"}
                stand.to("check/1")
                self.assertIn("mark-of-the-output mark-of-a-variable", stand.call("run", "check/1")[1])
                journal = stand.read_journal()
                self.assertIn("check/1", journal["results"])
                told = json.dumps([journal["results"], journal["current"]])
                self.assertNotIn("mark-of", told)

    def test_the_commit_a_command_was_started_with(self):
        stand = Stand(self, flow('[actions.check]\nreplace = { run = "echo x > made; git add made; git commit -qm made" }\n'))
        for name, value in [("user.name", "a"), ("user.email", "a@example.org")]:
            git(stand.work, "config", name, value)
        stand.to("check/1")
        before = stand.head()
        stand.call("run", "check/1")
        self.assertNotEqual(stand.head(), before)
        self.assertEqual(stand.read_journal()["results"]["check/1"]["heads"], {"shop": before})


class Upgrade(unittest.TestCase):
    """A journal of format 1 from before the results: they come from its marks and the last entry of its log."""

    def test_what_passed_before_is_not_done_again(self):
        stand = upgraded(self, 1)
        head = {"shop": stand.head()}
        stand.call("next")
        results = stand.read_journal()["results"]
        for step in ["check/1", "review/1"]:
            self.assertEqual([(one["result"], one["heads"]) for one in results[step]["found"]], [("passed", head)], step)
        self.assertEqual((results["review/2"]["result"], results["review/2"]["heads"], results["review/2"]["found"]), ("failed", None, []))

    def test_a_condition_that_was_found_not_to_match_again(self):
        """The log says it once, so its last entry can be of another commit; the mark is right."""
        stand = Stand(self, flow('[actions.check]\nreplace = { run = "true", paths = ["docs/*"] }\n'))
        stand.to("review/1")
        stand.commit("docs/a.md")
        stand.to("review/1")
        git(stand.work, "reset", "-q", "--hard", "HEAD~1")
        stand.to("review/1")
        before = stand.read_journal()
        journal = {key: value for key, value in before.items() if key != "results"}
        self.assertEqual([entry["result"] for entry in journal["log"] if entry["id"] == "check/1"], ["did not apply", "passed"])
        stand.journal.write_text(json.dumps(journal), encoding="utf-8")
        stand.call("next")
        told = stand.read_journal()["results"]["check/1"]
        self.assertEqual((told["result"], told["reason"], told["heads"], told["at"]),
                         ("did not apply", "no changed file matches docs/*", {"shop": stand.head()}, None))

    def test_the_stop_it_waits_in(self):
        stand = upgraded(self, 1)
        journal = stand.read_journal()
        journal.update(current=None, stop={"id": "review/2", "reason": "the reviewer asks for changes; after 3 attempts…\n\nits output"})
        stand.journal.write_text(json.dumps(journal), encoding="utf-8")
        stand.call("next")
        result = stand.read_journal()["results"]["review/2"]
        self.assertEqual((result["result"], result["reason"]), ("stopped", "the reviewer asks for changes"))

    def test_a_task_of_the_fast_path_that_went_back_to_plan(self):
        for entry, planned in [([], False), (["write-plan/1"], True)]:
            stand = Stand(self, fast_path=True)
            stand.to("build/1")
            journal = stand.read_journal()
            for key in ["began", "changes", "planned", "results"]:
                del journal[key]
            journal["log"] += [{**journal["log"][0], "action": "write-plan", "id": name} for name in entry]
            stand.journal.write_text(json.dumps(journal), encoding="utf-8")
            stand.call("next")
            self.assertEqual(stand.read_journal()["planned"], planned)


if __name__ == "__main__":
    unittest.main()
