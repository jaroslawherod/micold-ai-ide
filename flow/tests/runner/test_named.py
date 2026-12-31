"""The program with a chosen flow (specs/3062-spec-kit-preset/contracts/runner.md). All of it holds for a preset with
named flows; `light` keeps the answers it had, which `tests.test_presets.Light` records."""

import copy
import unittest
from unittest import mock

from micold_flow import cli, runner
from micold_flow import combine as module

from ..support import FLOW, step
from ..test_presets import NAMED, NAMED_HEAD, with_named
from .stand import Stand

PICK = {
    FLOW: NAMED_HEAD + '[actions.choose-flow]\nreplace = { step = "pick" }\n',
    **step("pick", {"step.toml": 'kind = "prompt"\ninstructions = "do.md"\n', "do.md": "Choose.\n"}),
}
DONE = "wait: report that the work is done"
PULL = "wait: report the pull request"


class Named(unittest.TestCase):
    def setUp(self):
        with_named(self)

    def stand(self, files=PICK, **context):
        stand = Stand(self, files, **context)
        stand.commit()
        return stand

    def chosen(self, flow, files=PICK, **context):
        """A task that has passed `choose-flow` with this flow."""
        stand = self.stand(files, **context)
        stand.to("choose-flow/1")
        stand.call("flow", flow)
        stand.call("done", "choose-flow/1")
        return stand

    def through(self, stand):
        """Go on to the end of Implement: the ids that were given and the line that says what to do then."""
        given, line = stand.passes()
        if line == "wait: hand in the plan":
            stand.call("at", "implement")
            more, line = stand.passes()
            given += more
        return given, line

    def shown(self, stand, flow):
        """The ids that `show --flow` lists up to the report."""
        return [s["id"] for a in stand.bundle["actions"] if a["action"] not in ("on-red", "on-changes", "on-conflict", "hand-off")
                for s in a["steps"] if s["when"]["flow"] is None or flow in module.listed(s["when"]["flow"])]

    def misuse(self, stand, said, name, *arguments):
        with self.assertRaisesRegex(runner.Misuse, said):
            stand.call(name, *arguments)

    # The choice

    def test_the_flow_is_kept_with_its_reason(self):
        stand = self.stand()
        stand.to("choose-flow/1")
        self.assertEqual(stand.call("flow", "bug", "label"), (0, "flow: bug"))
        journal = stand.read_journal()
        self.assertEqual((journal["flow"], journal["flow_why"]), ("bug", "label"))

    def test_a_name_that_the_preset_has_not_is_refused(self):
        stand = self.stand()
        stand.to("choose-flow/1")
        self.misuse(stand, 'there is no flow "bugg", did you mean "bug"', "flow", "bugg")
        self.assertEqual(stand.read_journal()["flow"], "default")

    def test_a_chosen_flow_is_not_chosen_again_elsewhere(self):
        stand = self.chosen("bug")
        self.assertEqual(stand.next(), "write-plan/1")
        self.misuse(stand, "the flow is chosen in choose-flow", "flow", "chore")

    def test_choose_flow_is_not_done_before_the_flow_is_named(self):
        stand = self.stand()
        stand.to("choose-flow/1")
        self.misuse(stand, "choose the flow first", "done", "choose-flow/1")
        stand.call("flow", "chore")
        self.assertEqual(stand.says("done", "choose-flow/1"), "passed: choose-flow/1")
        self.assertEqual(stand.next(), "write-plan/1")

    def test_each_flow_walks_the_steps_that_show_lists_for_it(self):
        for flow in NAMED["flows"]:
            with self.subTest(flow=flow):
                stand = self.chosen(flow, labels=["plan:file"])
                # `chore` is reviewed by these paths alone.
                stand.commit("docs/a.md")
                first = ["ready/1", "choose-flow/1"]
                given, line = self.through(stand)
                self.assertEqual(first + given, self.shown(stand, flow))
                self.assertEqual(line, PULL)

    # Changing the choice

    def test_choose_in_plan_gives_choose_flow_again_and_then_the_steps_of_plan(self):
        stand = self.chosen("bug")
        self.assertEqual(stand.next(), "write-plan/1")
        self.assertEqual(stand.says("choose"), "choose: the flow is chosen anew")
        self.assertEqual(stand.next(), "choose-flow/1")
        journal = stand.read_journal()
        self.assertEqual((journal["column"], journal["flow"]), ("plan", "default"))
        stand.call("flow", "chore")
        stand.call("done", "choose-flow/1")
        self.assertEqual(stand.next(), "write-plan/1")
        self.assertEqual(stand.read_journal()["column"], "plan")

    def test_choose_is_also_for_a_plan_that_was_invalid(self):
        stand = self.chosen("bug")
        self.through(stand)
        answer = stand.call("at", "plan")[1]
        self.assertIn("call `micold-flow choose`", answer)
        self.assertEqual(stand.next(), "write-plan/1")
        stand.call("choose")
        self.assertEqual(stand.next(), "choose-flow/1")

    def test_choose_is_refused_outside_plan_and_while_a_step_runs(self):
        stand = self.chosen("bug")
        stand.to("build/1")
        self.misuse(stand, "report the plan as invalid first", "choose")
        journal = stand.read_journal()
        journal.update(column="plan", running={"id": "build/1", "launch": "one", "run": "x"})
        stand.journal.write_text(__import__("json").dumps(journal), encoding="utf-8")
        self.misuse(stand, "a step runs", "choose")

    # An answer that comes late

    def test_answered_gives_the_step_in_hand_its_time_again(self):
        stand = self.chosen("bug")
        stand.to("build/1")
        with stand.later(130):
            self.assertEqual(stand.says("answered"), "answered")
            self.assertEqual(stand.says("done", "build/1"), "passed: build/1")
        self.assertNotIn("build/1", stand.read_journal()["attempts"])

    def test_answered_is_refused_without_a_prompt_or_skill_step_in_hand(self):
        stand = self.chosen("bug")
        self.misuse(stand, "the flow is not stopped", "answered")
        stand.to("review/1")
        self.misuse(stand, "the flow is not stopped", "answered")

    # A flow without a pull request

    def test_a_flow_whose_open_pr_does_not_apply_reports_that_the_work_is_done(self):
        stand = self.chosen("plan")
        given, line = self.through(stand)
        self.assertEqual(line, DONE)
        self.assertNotIn("open-pr/1", given)
        stand.call("at", "done")
        self.assertEqual(self.through(stand), (["hand-off/1"], "action done: hand-off"))

    def test_the_label_of_a_plan_in_a_file_asks_for_the_pull_request(self):
        stand = self.chosen("plan", labels=["plan:file"])
        given, line = self.through(stand)
        self.assertEqual((given[-1], line), ("open-pr/2", PULL))

    def test_a_task_that_came_back_has_a_pull_request(self):
        for reason in ["red", "changes", "conflict"]:
            with self.subTest(reason=reason):
                stand = self.chosen("plan")
                self.through(stand)
                stand.call("returned", reason)
                self.assertEqual(self.through(stand)[1], PULL)
                self.assertIn("Then report it again", stand.call("next")[1])

    def test_a_part_that_merged_begins_a_new_visit_that_reads_flow_and_labels(self):
        stand = self.chosen("plan", labels=["plan:file"])
        self.through(stand)
        stand.call("returned", "merged")
        self.assertEqual(self.through(stand)[1], PULL)
        stand = self.chosen("bug")
        self.through(stand)
        stand.call("returned", "merged")
        self.assertEqual(self.through(stand)[1], PULL)

    def test_a_replace_of_open_pr_that_passed_is_a_pull_request(self):
        files = {**PICK, FLOW: PICK[FLOW] + '[actions.open-pr]\nreplace = { run = "true", flow = "plan" }\n'}
        stand = self.chosen("plan", files)
        self.assertEqual(self.through(stand)[1], PULL)

    def test_a_condition_on_paths_alone_does_not_make_a_flow_without_a_pull_request(self):
        preset = copy.deepcopy(NAMED)
        preset["preset"]["open-pr"] = {"default": {"step": "open-pr", "paths": ["nothing/**"]}}
        real = module.layers
        fake = lambda name="light": preset if name == "spec-kit" else real(name)
        with mock.patch.object(module, "layers", fake), mock.patch.object(cli, "layers", fake):
            stand = self.chosen("bug")
            self.assertEqual(self.through(stand)[1], PULL)

    # No flow chosen

    def test_without_a_choice_the_flow_is_asked_for_and_never_a_report(self):
        stand = self.chosen("plan")
        self.through(stand)
        stand.journal.unlink()
        stand.call("at", "implement")
        code, answer = stand.call("next")
        self.assertEqual((code, answer.split("\n")[0]), (0, "wait: name the flow"), answer)
        self.assertIn("micold-flow flow <name>", answer)
        self.assertNotIn("report_done", answer)
        stand.call("flow", "plan")
        self.assertEqual(self.through(stand)[1], DONE)

    # Review rounds

    def test_each_verdict_that_counted_is_a_round_over_all_visits(self):
        stand = self.chosen("bug")
        stand.to("review/1")
        stand.call("begin", "review/1")
        stand.call("verdict", "review/1", "changes")
        stand.commit()
        stand.to("review/1")
        stand.call("begin", "review/1")
        stand.call("verdict", "review/1", "clean")
        self.through(stand)
        stand.call("returned", "red")
        self.through(stand)
        self.assertEqual(stand.read_journal()["rounds"], {"review/1": {"clean": 2, "changes": 1}})

    def test_a_verdict_that_does_not_count_is_no_round(self):
        stand = self.chosen("bug")
        stand.to("review/1")
        stand.call("begin", "review/1")
        stand.commit()
        stand.call("verdict", "review/1", "clean")
        self.assertEqual(stand.read_journal().get("rounds", {}), {})


class Light(unittest.TestCase):
    def test_the_new_calls_are_not_its_own(self):
        stand = Stand(self, {})
        stand.commit()
        stand.next()
        with self.assertRaisesRegex(runner.Misuse, "the flow is not stopped"):
            stand.call("answered")
        with self.assertRaisesRegex(runner.Misuse, "no choice to change"):
            stand.call("choose")


if __name__ == "__main__":
    unittest.main()
