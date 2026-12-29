"""Which step is next: order, conditions, the digest and the journal (contracts/runner.md)."""

import json
import unittest

from micold_flow import runner, worktrees

from ..support import RUBRIC, WORKER, opens_the_hand_off
from .stand import Stand, flow, git

COMMAND = {"step.toml": 'kind = "command"\nrun = "bash \\"$MICOLD_FLOW_STEP/do.sh\\""\n', "do.sh": "exit 0\n"}
PROMPT = {"step.toml": 'kind = "prompt"\ninstructions = "do.md"\n', "do.md": "Do it.\n"}


def skipped(*names):
    return "".join(f'[actions.{name}]\nskip = "not here"\n' for name in names)


class Order(unittest.TestCase):
    def test_the_preset(self):
        stand = Stand(self)
        self.assertEqual(stand.passes(), (["ready/1", "write-plan/1"], "wait: hand in the plan"))
        self.assertEqual(stand.next(), "wait: hand in the plan")
        stand.call("at", "implement")
        self.assertEqual(stand.passes(), (["build/1", "review/1", "open-pr/1"], "wait: report the pull request"))
        self.assertEqual(stand.next(), "wait: report the pull request")
        stand.call("at", "done")
        self.assertEqual(stand.passes(), (["hand-off/1"], "action done: hand-off"))
        self.assertEqual(stand.next(), "action done: hand-off")

    def test_before_and_after_an_action_that_is_skipped_or_replaced(self):
        stand = Stand(self, flow("""
[actions.check]
before = [{ run = "echo 1" }]
replace = { run = "echo 2" }
after = [{ run = "echo 3" }, { run = "echo 4" }]
[actions.review]
before = [{ run = "echo 5" }]
skip = "no"
after = [{ run = "echo 6" }]
"""))
        stand.to("check/1")
        self.assertEqual(stand.passes("open-pr/1")[0], ["check/1", "check/2", "check/3", "check/4", "review/1", "review/2"])

    def test_the_same_step_until_it_passed(self):
        stand = Stand(self)
        self.assertEqual([stand.next(), stand.next()], ["ready/1", "ready/1"])

    def test_a_flow_with_only_the_hand_off(self):
        stand = Stand(self, {WORKER: "<!-- micold: replace -->\nDo it my way.\n"})
        self.assertEqual(stand.passes(), (["hand-off/1"], "action done: hand-off"))

    def test_the_fast_path_gives_no_action_of_plan(self):
        stand = Stand(self, flow('[actions.write-plan]\nbefore = [{ run = "exit 1" }]\n'), fast_path=True)
        self.assertEqual(stand.passes(), (["ready/1", "build/1", "review/1", "open-pr/1"], "wait: report the pull request"))
        self.assertIn("write-plan: left out, the task is on the fast path", stand.call("report")[1])

    def test_a_plan_that_does_not_hold(self):
        stand = Stand(self)
        stand.to("build/1")
        stand.call("at", "plan")
        self.assertEqual(stand.passes()[0], ["write-plan/1"])

    def test_a_task_on_the_fast_path_whose_worker_goes_back_to_plan(self):
        stand = Stand(self, flow('[actions.write-plan]\nbefore = [{ run = "exit 0" }]\n'), fast_path=True)
        stand.to("build/1")
        stand.call("at", "plan")
        self.assertEqual(stand.next(), "write-plan/1")
        # Said twice, and asked in a new session: it is still the plan that is due.
        stand.call("at", "plan")
        stand.launch = "two"
        self.assertEqual(stand.passes(), (["write-plan/1", "write-plan/2"], "wait: hand in the plan"))
        stand.call("at", "implement")
        self.assertEqual(stand.passes(), (["build/1", "review/1", "open-pr/1"], "wait: report the pull request"))
        stand.call("at", "todo")
        self.assertEqual(stand.passes()[0], ["ready/1", "build/1", "review/1", "open-pr/1"])

    def test_a_part_of_the_task_merged_and_more_follows(self):
        whole = ["build/1", "review/1", "open-pr/1"]
        stand = Stand(self)
        stand.to("build/1")
        self.assertEqual(stand.passes()[0], whole)
        self.assertIn("returned merged", stand.call("next")[1])
        self.assertIn("returned: merged", stand.call("returned", "merged")[1])
        self.assertEqual(stand.passes()[0], whole)
        # From a return, and from its report, too.
        stand.call("returned", "red")
        stand.call("returned", "merged")
        self.assertEqual(stand.passes()[0], whole)

    def test_a_merged_part_while_the_flow_plans(self):
        stand = Stand(self)
        stand.to("build/1")
        stand.call("at", "plan")
        stand.call("returned", "merged")
        self.assertEqual(stand.next(), "write-plan/1")

    def test_the_column_where_the_flow_is_changes_nothing(self):
        stand = Stand(self)
        stand.to("review/1")
        stand.call("at", "implement")
        self.assertEqual(stand.next(), "review/1")


class Answers(unittest.TestCase):
    """How a step of each kind is to be done."""

    def test_a_prompt(self):
        stand = Stand(self)
        code, answer = stand.call("next")
        self.assertEqual(code, 0)
        for text in ["step ready/1 (prompt): ready", f"{stand.folder}/defaults/ready/instructions.md", "micold-flow done ready/1",
                     "micold-flow failed ready/1", "30 minutes"]:
            self.assertIn(text, answer)

    def test_a_review(self):
        stand = Stand(self, flow('[actions.review]\nreplace = { step = "mine" }\n', ("mine", RUBRIC)))
        stand.to("review/1")
        answer = stand.call("next")[1]
        for text in ["agent `flow-mine`", "micold-flow begin review/1", "micold-flow verdict review/1 clean", stand.head()]:
            self.assertIn(text, answer)

    def test_a_prompt_with_a_model_and_a_skill(self):
        files = flow('[actions.prepare]\nbefore = [{ step = "asks" }]\nreplace = { step = "tidy" }\n',
                     ("asks", {**PROMPT, "step.toml": PROMPT["step.toml"] + 'harness.model = "m"\n'}),
                     ("tidy", {"step.toml": 'kind = "skill"\nskill = "house"\n'}))
        stand = Stand(self, {**files, ".claude/skills/house/SKILL.md": "---\nname: house\n---\nTidy.\n"})
        stand.to("prepare/1")
        self.assertIn("agent `flow-asks`", stand.call("next")[1])
        stand.to("prepare/2")
        self.assertIn("skill `task-flow:house`", stand.call("next")[1])

    def test_a_command(self):
        stand = Stand(self, flow('[actions.check]\nreplace = { run = "make test" }\n'))
        stand.to("check/1")
        answer = stand.call("next")[1]
        self.assertTrue(answer.startswith("step check/1 (command): make test\n"), answer)
        self.assertIn("micold-flow run check/1", answer)


class Conditions(unittest.TestCase):
    def after_review(self, condition, files=(), **context):
        """The stand at the step after the review that has this condition, and whether it is given."""
        stand = Stand(self, flow(f'[actions.review]\nafter = [{{ run = "true", {condition} }}]\n'), **context)
        stand.to("build/1")
        for name in files:
            stand.commit(name)
        return stand, "review/2" in stand.passes("open-pr/1")[0]

    def test_paths(self):
        self.assertTrue(self.after_review('paths = ["nothing", "vendor/**"]', ["vendor/a/b.c"])[1])
        self.assertFalse(self.after_review('paths = ["nothing", "vendor/**"]', ["src/vendor/a"])[1])

    def test_patterns(self):
        for pattern, name, matches in [
            ("vendor/**", "vendor/a/b.c", True), ("vendor/**", "vendor/a", True), ("vendor/**", "src/vendor/a", False),
            ("**/a.c", "a.c", True), ("**/a.c", "x/y/a.c", True), ("*.c", "a.c", True), ("*.c", "x/a.c", False),
            ("x/*/a.c", "x/y/a.c", True), ("x/*/a.c", "x/y/z/a.c", False), ("a.?", "a.c", True), ("a.[ch]", "a.h", True),
            ("a.[!ch]", "a.h", False), ("a.c", "a+c", False), ("**", "x/y", True), ("a[", "a[", True), ("é*", "éa", True),
            ("a.[c-", "a.[c-", True), ("[z-a]", "[z-a]", True), ("a[/]b", "a/b", False), ("x/**/a", "x/a", True), ("x**y", "x/z/y", True),
        ]:
            with self.subTest(pattern=pattern, name=name):
                self.assertEqual(worktrees.pattern(pattern).fullmatch(name) is not None, matches)

    def test_a_file_that_is_not_committed_and_one_that_was_moved_away(self):
        stand = Stand(self, flow('[actions.build]\nafter = [{ run = "true", paths = ["new.txt"] }, { run = "true", paths = ["README.md"] }]\n'))
        stand.to("build/1")
        (stand.work / "new.txt").write_text("x", encoding="utf-8")
        git(stand.work, "mv", "README.md", "OTHER.md")
        self.assertEqual(stand.passes("review/1")[0], ["build/1", "build/2", "build/3"])

    def test_a_change_of_the_base_alone_is_none_of_the_tasks(self):
        stand = Stand(self, flow('[actions.build]\nafter = [{ run = "true", paths = ["theirs.txt"] }]\n'))
        git(stand.work, "switch", "-q", "main")
        stand.commit("theirs.txt")
        git(stand.work, "update-ref", "refs/remotes/origin/main", "HEAD")
        git(stand.work, "switch", "-q", "work")
        stand.to("build/1")
        self.assertEqual(stand.passes("review/1")[0], ["build/1"])

    def test_paths_in_each_worktree(self):
        stand = Stand(self, flow('[actions.build]\nafter = [{ run = "true", paths = ["docs/*"] }]\n'), more=["site"])
        stand.to("build/1")
        stand.commit("docs/a.md", label="site")
        self.assertEqual(stand.passes("review/1")[0], ["build/1", "build/2"])

    def test_paths_around_the_hand_off_are_those_of_the_task(self):
        """The merge puts the branch into the default branch, so Git alone no longer tells them."""
        opens_the_hand_off(self)
        stand = Stand(self, flow('''
[actions.hand-off]
before = [{ run = "echo $MICOLD_FLOW_BASE $MICOLD_FLOW_HEAD > ../../seen", paths = ["docs/*"] }, { run = "true", paths = ["theirs.txt"] }]
'''))
        base = stand.head()
        stand.to("build/1")
        stand.commit("docs/a.md")
        stand.to("open-pr/1")
        head = stand.head()
        stand.passes()
        for merged in ["branch", "default branch"]:
            with self.subTest(merged):
                git(stand.work, "switch", "-q", "main")
                git(stand.work, "merge", "-q", "--no-ff", "-m", "merge", "work")
                stand.commit("theirs.txt")
                git(stand.work, "update-ref", "refs/remotes/origin/main", "HEAD")
                if merged == "branch":
                    git(stand.work, "switch", "-q", "work")
                stand.call("next")
                stand.call("at", "done")
                self.assertEqual(stand.passes()[0], ["hand-off/1", "hand-off/3"])
                self.assertEqual((stand.root / "seen").read_text(encoding="utf-8").split(), [base, head])
                stand.call("returned", "red")
                stand.passes()
                git(stand.work, "switch", "-q", "work")

    def test_labels_in_any_case(self):
        self.assertTrue(self.after_review('labels = ["other", "Docs"]', labels=["dOCS"])[1])
        stand, given = self.after_review('labels = ["docs"]', labels=["doc"])
        self.assertFalse(given)
        self.assertIn("review/2 true: did not apply, the issue has none of the labels docs", stand.call("report")[1])

    def test_all_that_are_given(self):
        self.assertFalse(self.after_review('labels = ["docs"], paths = ["a"]', ["b"], labels=["docs"])[1])
        self.assertTrue(self.after_review('labels = ["docs"], paths = ["a"]', ["a"], labels=["docs"])[1])

    def test_the_flow(self):
        self.assertTrue(self.after_review('flow = "default"')[1])
        chosen = flow('[actions.choose-flow]\nreplace = { step = "choose" }\n[actions.build]\nafter = [{ run = "true", flow = "bug" }]\n',
                      ("choose", PROMPT))
        for name, given in [("bug", ["build/1", "build/2"]), ("feature", ["build/1"])]:
            stand = Stand(self, chosen)
            stand.to("choose-flow/1")
            self.assertEqual(stand.call("flow", name)[0], 0)
            stand.to("build/1")
            self.assertEqual(stand.passes("review/1")[0], given)
            with self.assertRaises(runner.Misuse):
                stand.call("flow", "other")

    CHOSEN = '[actions.choose-flow]\nreplace = { step = "choose" }\n[actions.build]\nafter = [{ run = "true", flow = "bug" }]\n'

    def test_what_names_the_call_that_chooses(self):
        for kind in [PROMPT, {"step.toml": 'kind = "command"\nrun = "true"\n'}]:
            stand = Stand(self, flow(self.CHOSEN, ("choose", kind)))
            self.assertNotIn("micold-flow flow", stand.call("next")[1].replace("flow <name>` with the flow that choose-flow chose", ""))
            stand.to("choose-flow/1")
            self.assertIn("micold-flow flow <name>", stand.call("next")[1])
            passed = stand.call(*(["done", "choose-flow/1"] if kind is PROMPT else ["run", "choose-flow/1"]))[1]
            self.assertIn("micold-flow flow <name>", passed)
            self.assertEqual(stand.call("flow", "bug")[0], 0)

    def test_the_first_call_names_the_flow_only_past_to_do(self):
        stand = Stand(self, flow(self.CHOSEN, ("choose", PROMPT)))
        self.assertIn("When it is past To do, then also call `micold-flow flow <name>`", stand.call("next")[1])

    def test_a_review_in_done_reads_what_the_merge_brought_in(self):
        """After the merge `origin` holds the branch, so a diff against it is empty."""
        opens_the_hand_off(self)
        stand = Stand(self, flow('[actions.hand-off]\nbefore = [{ step = "mine" }]\n', ("mine", RUBRIC)))
        base = stand.head()
        stand.to("build/1")
        stand.commit()
        stand.to("open-pr/1")
        head = stand.head()
        stand.passes()
        git(stand.work, "update-ref", "refs/remotes/origin/main", "HEAD")
        stand.call("at", "done")
        self.assertIn(f"commit {head} against {base}.", stand.call("next")[1])

    def test_a_second_merge_keeps_where_the_task_began(self):
        opens_the_hand_off(self)
        stand = Stand(self, flow('[actions.hand-off]\nbefore = [{ run = "echo $MICOLD_FLOW_BASE $MICOLD_FLOW_HEAD > ../../seen" }]\n'))
        base = stand.head()
        stand.to("build/1")
        for name in ["one.txt", "two.txt"]:
            stand.commit(name)
            stand.passes()
            head = stand.head()
            git(stand.work, "update-ref", "refs/remotes/origin/main", "HEAD")
            stand.call("at", "done")
            stand.passes()
            self.assertEqual((stand.root / "seen").read_text(encoding="utf-8").split(), [base, head])
            stand.call("returned", "red")

    def test_a_done_step_sees_the_paths_of_every_part(self):
        opens_the_hand_off(self)
        stand = Stand(self, flow('[actions.hand-off]\nbefore = [{ run = "echo $MICOLD_FLOW_BASE > ../../seen", paths = ["one.txt"] }]\n'))
        base = stand.head()
        stand.to("build/1")
        stand.commit("one.txt")
        stand.passes()
        git(stand.work, "update-ref", "refs/remotes/origin/main", "HEAD")
        stand.call("returned", "merged")
        stand.commit("two.txt")
        stand.passes()
        git(stand.work, "update-ref", "refs/remotes/origin/main", "HEAD")
        stand.call("at", "done")
        self.assertIn("hand-off/1", stand.passes()[0])
        self.assertEqual((stand.root / "seen").read_text(encoding="utf-8").split(), [base])

    def test_the_flow_after_the_journal_was_lost(self):
        stand = Stand(self, flow(self.CHOSEN, ("choose", PROMPT)))
        stand.to("choose-flow/1")
        stand.call("flow", "bug")
        stand.to("build/1")
        self.assertNotIn("micold-flow flow", stand.call("at", "plan")[1])
        stand.journal.unlink()
        self.assertIn("micold-flow flow <name>", stand.call("next")[1])
        self.assertIn("micold-flow flow <name>", stand.call("at", "implement")[1])
        self.assertEqual(stand.call("flow", "bug"), (0, "flow: bug"))
        self.assertEqual(stand.passes("review/1")[0], ["build/1", "build/2"])
        with self.assertRaises(runner.Misuse):
            stand.call("flow", "feature")
        stand.journal.unlink()
        self.assertIn("micold-flow flow <name>", stand.call("returned", "red")[1])
        self.assertEqual(stand.call("flow", "bug"), (0, "flow: bug"))

    def test_no_flow_without_a_step_that_chooses(self):
        stand = Stand(self)
        self.assertNotIn("micold-flow flow", stand.call("next")[1])
        with self.assertRaises(runner.Misuse):
            stand.call("flow", "bug")

    def test_a_replacing_step_that_does_not_match(self):
        files = flow('[actions.review]\nreplace = { step = "mine", labels = ["docs"] }\n', ("mine", RUBRIC))
        for labels, given in [([], "review/2"), (["docs"], "review/1")]:
            stand = Stand(self, files, labels=labels)
            stand.to("build/1")
            self.assertEqual(stand.passes("open-pr/1")[0], ["build/1", given])


class Refusals(unittest.TestCase):
    def test_no_context_stops_every_call(self):
        for spoil in ["missing", "{", "[]", '{"format": 1}', json.dumps({"format": 2})]:
            stand = Stand(self)
            stand.next()
            path = stand.root / "context.json"
            path.unlink() if spoil == "missing" else path.write_text(spoil, encoding="utf-8")
            for call in [["next"], ["run", "ready/1"], ["begin", "ready/1"], ["verdict", "ready/1", "clean"], ["done", "ready/1"],
                         ["failed", "ready/1", "x"], ["flow", "x"], ["returned", "red"], ["at", "plan"], ["answered"], ["report"]]:
                code, answer = stand.call(*call)
                self.assertEqual((code, answer.split("\n")[0]), (2, "stop: ask your coordinator"), (spoil, call))

    def test_nothing_of_the_flow(self):
        for name in ["MICOLD_FLOW_DIR", "MICOLD_FLOW_CONTEXT", "MICOLD_FLOW_JOURNAL", "MICOLD_FLOW_REPOS"]:
            stand = Stand(self)
            environment = stand.environment()
            del environment[name]
            code, answer = runner.call("next", [], environment, "micold-flow")
            self.assertEqual(code, 2)
            self.assertIn(name, answer)

    def test_a_worktree_that_is_not_there(self):
        stand = Stand(self)
        stand.context["repositories"].append({"label": "site", "base": "main", "harness": False})
        stand.write_context()
        code, answer = stand.call("next")
        self.assertEqual(code, 2)
        self.assertIn("site", answer)

    def test_a_base_that_was_never_fetched(self):
        stand = Stand(self, flow('[actions.build]\nafter = [{ run = "true", paths = ["a"] }]\n'))
        git(stand.work, "update-ref", "-d", "refs/remotes/origin/main")
        stand.to("build/1")
        stand.call("done", "build/1")
        code, answer = stand.call("next")
        self.assertEqual((code, "origin/main" in answer), (2, True), answer)

    def test_a_step_whose_files_were_changed(self):
        files = flow('[actions.check]\nreplace = { step = "mine" }\n', ("mine", COMMAND))
        script = "steps/mine/do.sh"
        for name, change in [("text", lambda path: path.write_text("exit 1\n", encoding="utf-8")), ("bit", lambda path: path.chmod(0o755)),
                             ("gone", lambda path: path.unlink()), ("more", lambda path: (path.parent / "x").write_text("", encoding="utf-8"))]:
            with self.subTest(name):
                stand = Stand(self, files)
                stand.to("check/1")
                change(stand.folder / script)
                for call in [["next"], ["run", "check/1"]]:
                    code, answer = stand.call(*call)
                    self.assertEqual((code, answer.split("\n")[0]), (2, "stop: ask your coordinator"))
                    self.assertIn("check/1", answer)

    def test_a_call_for_another_step(self):
        stand = Stand(self)
        for call in [["done", "ready/1"], ["done", "nosuch/1"]]:
            with self.assertRaises(runner.Misuse):
                stand.call(*call)
        stand.next()
        for call in [["done", "build/1"], ["run", "ready/1"], ["begin", "ready/1"], ["verdict", "ready/1", "clean"], ["answered"]]:
            with self.assertRaises(runner.Misuse):
                stand.call(*call)
        self.assertEqual(stand.next(), "ready/1")


class Journal(unittest.TestCase):
    def test_a_missing_one_starts_over(self):
        stand = Stand(self)
        self.assertIn("micold-flow at", stand.call("next")[1])
        self.assertNotIn("micold-flow at", stand.call("next")[1])
        stand.to("build/1")
        stand.journal.unlink()
        self.assertEqual(stand.next(), "ready/1")
        stand.call("at", "implement")
        self.assertEqual(stand.next(), "build/1")

    def test_written_after_each_call(self):
        stand = Stand(self)
        stand.next()
        self.assertEqual(stand.read_journal()["current"]["id"], "ready/1")
        stand.call("done", "ready/1")
        self.assertEqual(stand.read_journal()["marks"], {"ready/1": {"result": "passed"}})

    def test_of_a_newer_format(self):
        stand = Stand(self)
        stand.journal.write_text('{"format": 2}', encoding="utf-8")
        self.assertEqual(stand.call("next")[0], 2)
        self.assertEqual(stand.read_journal(), {"format": 2})


if __name__ == "__main__":
    unittest.main()
