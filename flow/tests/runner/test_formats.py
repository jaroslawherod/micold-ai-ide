"""Every format that a running task may still hold is read, and its journal is continued (contracts/bundle.md, *Formats*).

`tests/bundles/<format>/` was written once, by the program of that format, and is never changed: a test that fails here
means that a running task would break."""

import json
import shutil
import unittest
from pathlib import Path

from micold_flow import combine, runner

from .stand import Stand

BUNDLES = Path(__file__).resolve().parent.parent / "bundles"


def upgraded(test, number):
    """The task of the example of a format, with the commits that its journal names."""
    folder = BUNDLES / str(number)
    bundle, context = (json.loads((folder / name).read_text(encoding="utf-8")) for name in ["bundle.json", "context.json"])
    test.assertEqual((bundle["format"], context["format"]), (number, number))
    stand = Stand(test, bundle=bundle, **context)
    for name, text in [("vendor/a.txt", "taken in\n"), ("work.txt", "work\n"), ("work.txt", "better\n")]:
        stand.commit(name, text)
    shutil.copy(folder / "journal.json", stand.journal)
    stand.launch = "two"
    return stand


class Formats(unittest.TestCase):
    def test_there_is_an_example_of_each(self):
        held = sorted(path.name for path in BUNDLES.iterdir() if path.name.isdigit())
        self.assertEqual(held, sorted(str(number) for number in range(1, max(combine.FORMAT, runner.FORMAT) + 1)))

    def test_1_goes_on_to_the_end(self):
        stand = upgraded(self, 1)
        # The review was in hand, for a commit that `check` passed for.
        self.assertEqual(stand.passes(), (["review/2", "review/3", "review/4", "open-pr/1"], "wait: report the pull request"))
        report = stand.call("report")[1]
        self.assertIn("Flow: bug\n", report)
        self.assertIn("- check/1 test: failed, it ended with 1\n", report)
        stand.call("returned", "red")
        self.assertEqual(stand.passes()[0], ["on-red/1", "check/1", "review/1", "review/2", "review/3", "review/4"])
        stand.call("at", "done")
        self.assertEqual(stand.passes(), (["hand-off/1"], "action done: hand-off"))

    def test_1_keeps_its_counts(self):
        stand = upgraded(self, 1)
        for answer in ["failed: review/2", "stop: ask your coordinator"]:
            self.assertEqual(stand.next(), "review/2")
            stand.call("begin", "review/2")
            self.assertEqual(stand.says("verdict", "review/2", "changes"), answer)


if __name__ == "__main__":
    unittest.main()
