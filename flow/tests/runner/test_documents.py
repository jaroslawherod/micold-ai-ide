"""Steps about documents (`of`): what passed for the documents as they are is not done again, also after the journal is
lost (specs/3062-spec-kit-preset/contracts/runner.md, *Work that is already there*)."""

import json
import re
import shlex
import subprocess
import unittest

from micold_flow import runner

from ..support import FLOW, step
from ..test_presets import NAMED_HEAD, with_named
from .stand import GIT, Stand

SPEC = "specs/12-cart/spec.md"
OF = 'of = ["specs/*/spec.md"]\n'
SPECIFY = step("specify", {"step.toml": 'kind = "prompt"\ninstructions = "do.md"\n' + OF, "do.md": "Write it.\n"})
REVIEW = step("review-spec", {"step.toml": 'kind = "review"\nrubric = "rubric.md"\n' + OF, "rubric.md": "Read it.\n"})
PICK = step("pick", {"step.toml": 'kind = "prompt"\ninstructions = "do.md"\n', "do.md": "Choose.\n"})
CHOICE = NAMED_HEAD + '[actions.choose-flow]\nreplace = { step = "pick" }\n'
FILES = {FLOW: CHOICE + '[actions.build]\nbefore = [{ step = "specify" }, { step = "review-spec" }]\n',
         **PICK, **SPECIFY, **REVIEW}
TRAILER = re.compile(r"^Micold-Flow-Passed: (\S+) (sha256:[0-9a-f]{64})$")


class Documents(unittest.TestCase):
    def setUp(self):
        with_named(self)

    def stand(self, files=FILES):
        """A task of the flow `bug` with its specification committed, at the first step of `build`."""
        stand = Stand(self, files)
        stand.commit()
        stand.commit(SPEC, "one\n")
        self.to_build(stand)
        return stand

    def to_build(self, stand):
        stand.to("choose-flow/1")
        stand.call("flow", "bug")
        stand.call("done", "choose-flow/1")
        stand.passes("write-plan/1")
        stand.call("done", "write-plan/1")
        stand.call("at", "implement")

    def passes(self, stand, name, commit=True):
        """End the step that is given and make the commit that the answer asks for: its trailer."""
        kind = stand.given().split()[2]
        if kind == "(review):":
            stand.call("begin", name)
            code, answer = stand.call("verdict", name, "clean")
        else:
            code, answer = stand.call("done", name)
        self.assertEqual((code, answer.split("\n")[0]), (0, f"passed: {name}"), answer)
        asked = re.search(r"`(git commit --allow-empty [^`]*)`", answer)
        if not asked:
            return None
        parts = shlex.split(asked[1])
        if commit:
            subprocess.run(["git", "-C", str(stand.work), *parts[1:]], env={**GIT, "PATH": "/usr/bin:/bin"}, check=True,
                           capture_output=True)
        return TRAILER.match(parts[-1])

    def both_pass(self, stand):
        return [self.passes(stand, "build/1"), self.passes(stand, "build/2")]

    def lose_the_journal(self, stand):
        """A new session on a new volume: the branch is all that is left."""
        stand.journal.unlink()
        stand.launch = "two"
        self.to_build(stand)

    def test_the_answer_asks_for_an_empty_commit_with_the_step_and_the_digest_of_its_documents(self):
        stand = self.stand()
        before = stand.head()
        trailer = self.passes(stand, "build/1")
        self.assertEqual(trailer[1], "specify")
        self.assertNotEqual(stand.head(), before)
        # The same documents, so the same digest; another file of the branch is none of them.
        stand.commit("work.py")
        self.assertEqual(self.passes(stand, "build/2", commit=False)[2], trailer[2])

    def test_files_that_are_not_committed_are_refused(self):
        stand = self.stand()
        (stand.work / "draft.md").write_text("x\n", encoding="utf-8")
        self.assertIn("Commit or remove these files first", stand.call("next")[1])
        with self.assertRaisesRegex(runner.Misuse, "draft.md"):
            stand.call("done", "build/1")
        (stand.work / "draft.md").unlink()
        self.passes(stand, "build/1")
        self.assertEqual(stand.next(), "build/2")
        (stand.work / "draft.md").write_text("x\n", encoding="utf-8")
        stand.call("begin", "build/2")
        with self.assertRaisesRegex(runner.Misuse, "draft.md"):
            stand.call("verdict", "build/2", "clean")

    def test_a_review_that_asks_for_changes_asks_for_no_commit(self):
        stand = self.stand()
        self.passes(stand, "build/1")
        stand.next()
        stand.call("begin", "build/2")
        self.assertNotIn("allow-empty", stand.call("verdict", "build/2", "changes")[1])

    def test_a_step_without_such_a_file_passes_without_a_commit(self):
        stand = Stand(self, FILES)
        stand.commit()
        self.to_build(stand)
        self.assertEqual(self.both_pass(stand), [None, None])

    def test_passed_work_is_kept_over_a_new_visit(self):
        stand = self.stand()
        self.both_pass(stand)
        stand.call("returned", "merged")
        self.assertEqual(stand.next(), "build/3")
        results = stand.read_journal()["results"]
        self.assertEqual([(results[one]["result"], results[one]["code"]) for one in ("build/1", "build/2")],
                         [("did not apply", "unchanged")] * 2)

    def test_passed_work_is_kept_when_the_journal_is_lost(self):
        stand = self.stand()
        self.both_pass(stand)
        self.lose_the_journal(stand)
        self.assertEqual(stand.next(), "build/3")

    def test_a_later_step_of_the_same_documents_covers_the_one_before(self):
        stand = self.stand()
        self.passes(stand, "build/1", commit=False)
        # The review's correction changed the specification, and only the review's commit was made for it.
        stand.commit(SPEC, "two\n")
        self.passes(stand, "build/2")
        self.lose_the_journal(stand)
        self.assertEqual(stand.next(), "build/3")

    def test_a_later_step_that_is_not_of_this_flow_covers_nothing(self):
        files = {**FILES, FLOW: CHOICE + ('[actions.build]\nbefore = [{ step = "specify", flow = "bug" }, '
                                          '{ step = "review-spec", flow = ["bug", "chore"] }]\n')}
        stand = self.stand(files)
        self.passes(stand, "build/1", commit=False)
        self.passes(stand, "build/2")
        journal = stand.read_journal()
        journal["flow"] = "chore"
        stand.journal.write_text(json.dumps(journal), encoding="utf-8")
        stand.call("returned", "merged")
        self.assertEqual(stand.next(), "build/3")

    def test_an_earlier_step_covers_nothing_after_it(self):
        stand = self.stand()
        self.passes(stand, "build/1")
        self.lose_the_journal(stand)
        self.assertEqual(stand.next(), "build/2")

    def test_a_changed_document_brings_its_review_back(self):
        stand = self.stand()
        self.both_pass(stand)
        stand.commit(SPEC, "two\n")
        stand.call("returned", "merged")
        self.assertEqual(stand.next(), "build/1")
        self.passes(stand, "build/1", commit=False)
        self.assertEqual(stand.next(), "build/2")

    def test_within_a_visit_a_later_change_starts_no_earlier_step_again(self):
        stand = self.stand()
        self.passes(stand, "build/1")
        stand.commit(SPEC, "two\n")
        self.assertEqual(stand.next(), "build/2")

    def test_what_the_default_branch_has_is_not_the_tasks_work(self):
        stand = self.stand()
        self.both_pass(stand)
        subprocess.run(["git", "-C", str(stand.work), "update-ref", "refs/remotes/origin/main", "HEAD"], check=True)
        stand.call("returned", "merged")
        # Nothing of the documents differs from the default branch now, so there is no digest to compare.
        self.assertEqual(stand.next(), "build/1")


if __name__ == "__main__":
    unittest.main()
