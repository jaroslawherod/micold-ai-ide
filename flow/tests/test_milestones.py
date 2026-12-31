"""`micold-flow milestones` (contracts/helpers.md): how far each milestone of an issue's task list is, read where the
default branch stands."""

import json
import tempfile
import unittest
from pathlib import Path

from micold_flow import milestones

from .runner.stand import git, repository
from .support import write
from .test_presets import printed

ISSUE = 12
PATH = f"specs/{ISSUE}-cart/tasks.md"


def task(number, done=False):
    return f"- [{'X' if done else ' '}] T{number:03d} [US1] Task {number} in `src/cart.py`\n"


def listed(*done, more=""):
    """A task list of two milestones, T001 to T002 and T003; `done` are the ticked tasks. `more` follows the list."""
    tasks = "".join(task(number, number in done) for number in (1, 2, 3))
    return (f"# Tasks: cart\n\n## Phase 1\n\n{tasks}\n## Milestones\n\nEach milestone merges on its own.\n\n"
            "### M1 — The cart 🎯 MVP\n\n- **Tasks**: T001–T002\n- **Deliverable**: a cart holds what was\n  put into it.\n"
            "- **Depends on**: —\n\n"
            f"### M2 — Payment\n\n- **Tasks**: T003\n- **Deliverable**: the cart can be paid.\n{more}")


class Milestones(unittest.TestCase):
    def work(self, files):
        """A checkout on a branch whose `origin/main` holds these files."""
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        root = Path(scratch.name) / "work"
        repository(root, files)
        return root

    def read(self, *done, more="", tasks=""):
        root = self.work({PATH: listed(*done, more=more).replace("## Milestones", f"{tasks}\n## Milestones")})
        return milestones.read(root, ISSUE)

    def states(self, answer):
        return [(one["id"], one["state"]) for one in answer["milestones"]]

    def test_none_is_merged(self):
        answer = self.read()
        self.assertEqual(self.states(answer), [("M1", "open"), ("M2", "open")])
        self.assertEqual((answer["next"], answer["closing"]), ("M1", None))
        self.assertEqual(answer["milestones"][0],
                         {"id": "M1", "name": "The cart", "state": "open", "goal": "a cart holds what was put into it.", "path": PATH})

    def test_one_is_merged_and_the_other_is_the_closing_one(self):
        answer = self.read(1, 2)
        self.assertEqual(self.states(answer), [("M1", "merged"), ("M2", "open")])
        self.assertEqual((answer["next"], answer["closing"]), ("M2", "M2"))

    def test_all_merged_leaves_nothing_next(self):
        answer = self.read(1, 2, 3)
        self.assertEqual(self.states(answer), [("M1", "merged"), ("M2", "merged")])
        self.assertEqual((answer["next"], answer["closing"]), (None, None))
        self.assertIn("next: none", milestones.words(answer))
        self.assertNotIn("closing", milestones.words(answer))

    def test_a_milestone_added_on_the_way_takes_over_as_closing(self):
        more = "\n### M3 — Refunds\n\n- **Tasks**: T004\n- **Deliverable**: a payment can be undone.\n"
        answer = self.read(1, 2, 3, more=more, tasks=task(4))
        self.assertEqual(self.states(answer), [("M1", "merged"), ("M2", "merged"), ("M3", "open")])
        self.assertEqual((answer["next"], answer["closing"]), ("M3", "M3"))

    def test_a_number_after_the_letter_is_part_of_the_id(self):
        more = "".join(f"\n### {one} — Refunds\n\n- **Tasks**: T00{at}\n- **Deliverable**: a refund.\n"
                       for at, one in enumerate(("M1a2", "M5e6a"), 4))
        answer = self.read(1, 2, more=more, tasks=task(4) + task(5))
        self.assertEqual(self.states(answer), [("M1", "merged"), ("M2", "open"), ("M1a2", "open"), ("M5e6a", "open")])
        self.assertEqual(answer["milestones"][1]["goal"], "the cart can be paid.")

    def test_some_tasks_ticked_is_part(self):
        answer = self.read(1)
        self.assertEqual(self.states(answer), [("M1", "part"), ("M2", "open")])
        self.assertEqual(answer["next"], "M1")

    def test_no_task_list_does_not_hold(self):
        root = self.work({"specs/13-other/tasks.md": listed(), "README.md": "x\n"})
        with self.assertRaisesRegex(milestones.Not, r"has no specs/12-\*/tasks\.md"):
            milestones.read(root, ISSUE)

    def test_a_list_without_milestones_does_not_hold(self):
        root = self.work({PATH: "# Tasks\n\n" + task(1)})
        with self.assertRaisesRegex(milestones.Not, "has no milestone under"):
            milestones.read(root, ISSUE)

    def test_a_task_that_the_list_does_not_have_does_not_hold(self):
        more = "\n### M3 — Refunds\n\n- **Tasks**: T004, T007\n"
        with self.assertRaisesRegex(milestones.Not, "M3 names tasks that the list does not have: T004, T007"):
            self.read(more=more)

    def test_a_withdrawn_task_is_known_and_not_counted(self):
        more = "\n### M3 — Refunds\n\n- **Tasks**: T004–T006 (T005 withdrawn)\n"
        tasks = task(4, True) + "- [-] T005 Withdrawn (D19): not built.\n" + task(6, True)
        answer = self.read(1, 2, 3, more=more, tasks=tasks)
        self.assertEqual(self.states(answer), [("M1", "merged"), ("M2", "merged"), ("M3", "merged")])

    def test_a_range_includes_the_lettered_tasks_between_its_ends(self):
        def lettered(name, done=True):
            return f"- [{'x' if done else ' '}] {name} [US1] Part\n"

        # T005 is split into two, T004 and T007 keep their number beside a lettered one, and T008 has no task.
        tasks = "".join([task(4, True), lettered("T004a"), lettered("T005a"), lettered("T005b", False), task(6, True),
                         task(7, True), lettered("T007a"), lettered("T008a"), lettered("T009a"), lettered("T009b"),
                         lettered("T009c")])
        ends = {"T004–T008": [4, "4a", "5a", "5b", 6, 7, "7a", "8a"], "T008a–T008a": ["8a"],
                "T009a–T009c": ["9a", "9b", "9c"], "T004a–T006": ["4a", "5a", "5b", 6]}

        def full(n):
            digits = str(n).rstrip("abc")
            return f"T{int(digits):03d}{str(n)[len(digits):]}"

        known = {full(n) for n in (4, "4a", "5a", "5b", 6, 7, "7a", "8a", "9a", "9b", "9c")}
        for written, names in ends.items():
            with self.subTest(written=written):
                wanted = [full(n) for n in names]
                self.assertEqual(milestones.ids(written, "T", known), wanted)
        more = "\n### M3 — Split\n\n- **Tasks**: T004–T008\n"
        self.assertEqual(self.states(self.read(1, 2, 3, more=more, tasks=tasks))[-1], ("M3", "part"))

    def test_a_number_of_a_range_with_no_task_at_all_does_not_hold(self):
        more = "\n### M3 — Gap\n\n- **Tasks**: T004–T006\n"
        with self.assertRaisesRegex(milestones.Not, "M3 names tasks that the list does not have: T005$"):
            self.read(more=more, tasks=task(4) + "- [ ] T006a [US1] Part\n")

    def test_a_milestone_with_a_letter_is_a_milestone_of_its_own(self):
        more = ("\n### M2a — Defaults\n\n- **Tasks**: T004\n\n### M2b — Removal\n\n- **Tasks**: T005\n")
        answer = self.read(1, 2, 3, more=more, tasks=task(4, True) + task(5))
        self.assertEqual(self.states(answer)[2:], [("M2a", "merged"), ("M2b", "open")])

    def test_the_list_is_read_where_the_default_branch_stands(self):
        root = self.work({PATH: listed()})
        write(root, {PATH: listed(1, 2)})
        git(root, "commit", "-q", "-a", "-m", "ticked on the branch")
        self.assertEqual(milestones.read(root, ISSUE)["next"], "M1")
        self.assertEqual(milestones.read(root, ISSUE, "HEAD")["next"], "M2")

    def test_the_command_prints_lines_or_json(self):
        root = str(self.work({PATH: listed(1, 2)}))
        code, out = printed(["milestones", str(ISSUE), "--root", root])
        self.assertEqual((code, out.split("\n")[-3:]), (0, ["next: M2", "closing: M2", ""]))
        self.assertIn(f"M1 The cart: merged. a cart holds what was put into it. ({PATH})", out)
        code, out = printed(["milestones", str(ISSUE), "--root", root, "--json"])
        self.assertEqual((code, json.loads(out)["next"]), (0, "M2"))

    def test_the_command_ends_with_1_for_what_does_not_hold_and_2_for_what_it_cannot_read(self):
        root = str(self.work({PATH: listed()}))
        self.assertEqual(printed(["milestones", "99", "--root", root])[0], 1)
        self.assertEqual(printed(["milestones", str(ISSUE), "--root", root, "--ref", "origin/nope"])[0], 2)


if __name__ == "__main__":
    unittest.main()
