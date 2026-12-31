"""The presets (specs/3062-spec-kit-preset/contracts/preset.md): what `light` gives, and what a preset with named flows gives.

`tests/bundles/light-answers/` holds what the program answered before the second preset came. It is never recorded anew for
a change of the framework: a test that fails there means that a project of `light` gets something else now (SC-006)."""

import io
import json
import shutil
import os
import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

from micold_flow import cli, text
from micold_flow import combine as module
from micold_flow.combine import combine
from micold_flow.files import RELEASE, default_step, default_steps

from .runner.stand import Stand
from .support import FLOW, HEAD, RUBRIC, WORKER, action, combined, project, step, write
from .test_general import FIXTURES, SPEC_KIT, needed_skills, speckit_project

FLOW_ROOT = Path(__file__).resolve().parent.parent
ANSWERS = FLOW_ROOT / "tests" / "bundles" / "light-answers"

# A project of `light` that uses each part of a flow file: before, replace and after, a condition, a step of its own that
# runs in the conversation and one that is a review, and worker instructions.
OWN = {
    FLOW: HEAD + """[actions.prepare]
before = [{ run = "true" }]
[actions.review-plan]
after = [{ step = "security" }]
[actions.build]
after = [{ step = "notes", flow = "default" }]
[actions.check]
replace = { run = "echo checked" }
after = [{ run = "echo slow", paths = ["src/**"] }]
[actions.review]
replace = { run = "echo docs", labels = ["docs"] }
""",
    WORKER: "Answer in English.\n",
    **step("security", {"step.toml": 'kind = "review"\nrubric = "rubric.md"\n', "rubric.md": "Read the plan.\n"}),
    **step("notes", {"step.toml": 'kind = "prompt"\ninstructions = "do.md"\nharness.minutes = 5\n', "do.md": "Write notes.\n"}),
}
PROJECTS = {"own": OWN, "none": {}}


def said(*arguments):
    """The bytes that a command of the program prints, as it is."""
    done = subprocess.run([sys.executable, "-P", "-m", "micold_flow", *arguments], capture_output=True, check=True,
                          env={"PATH": os.environ["PATH"], "PYTHONPATH": str(FLOW_ROOT), "PYTHONDONTWRITEBYTECODE": "1"})
    return done.stdout.decode("utf-8")


def walked(test, files):
    """Each answer of a task that goes through the whole flow and comes back once for each reason."""
    stand = Stand(test, files)
    stand.commit()
    out = []

    def call(name, *arguments):
        code, answer = stand.call(name, *arguments)
        out.append(f"$ {name} {' '.join(arguments)}".rstrip() + f"\n[{code}] {answer}\n")
        return answer

    def walk():
        while True:
            answer = call("next").removeprefix("cut off: run it again\n")
            if not answer.startswith("step "):
                return answer
            name, kind = answer.split("\n")[0].split(maxsplit=3)[1:3]
            if kind == "(command):":
                call("run", name)
            elif kind == "(review):":
                call("begin", name)
                call("verdict", name, "clean")
            else:
                call("done", name)

    walk()
    call("at", "implement")
    walk()
    for reason in ["red", "changes", "conflict", "merged"]:
        call("returned", reason)
        walk()
    call("at", "done")
    walk()
    call("report")
    return "".join(out).replace(str(stand.root), "<root>")


def answers(test, files):
    """What a project of these files is given, by the name of the file that holds it."""
    root = str(project(test, files))
    bundle = combine(root).text().replace(f'"release":"{RELEASE}"', '"release":"<release>"')
    return {
        "bundle.json": bundle,
        "index.md": combine(root).bundle["index"],
        "show.txt": said("show", "--root", root),
        "show.json": said("show", "--root", root, "--json"),
        "next.txt": walked(test, files),
    }


class Order(unittest.TestCase):
    """A bundle is the same on every machine: the order of a step's files is not the file system's."""

    def test_the_files_of_a_default_step_are_in_the_order_of_their_names(self):
        for name in default_steps():
            self.assertEqual(list(default_step(name)), sorted(default_step(name)), name)


class Light(unittest.TestCase):
    """FR-001, SC-006: a project of `light`, and one without files, get what they got before."""

    def test_the_answers_are_those_from_before_byte_for_byte(self):
        for name, files in PROJECTS.items():
            for file, text in answers(self, files).items():
                with self.subTest(project=name, file=file):
                    self.assertEqual(text, (ANSWERS / name / file).read_bytes().decode("utf-8"))


# A preset with named flows made of the default steps there are, for what every such preset has.
NAMED = {
    "framework": {},
    "flows": ["bug", "chore", "plan"],
    "given_up": {"plan": "Queue it again."},
    "preset": {
        "ready": {"default": {"step": "ready"}},
        "write-plan": {"default": {"step": "write-plan"}},
        "build": {"default": {"step": "build", "flow": ["bug", "chore"]}},
        "review": {"default": [{"step": "review", "flow": "bug"},
                               {"step": "review", "flow": "chore", "paths": ["docs/**"]}]},
        "open-pr": {"default": [{"step": "open-pr", "flow": ["bug", "chore"]},
                                {"step": "open-pr", "flow": "plan", "labels": ["plan:file"]}]},
        "hand-off": {"default": {"step": "hand-off"}},
    },
}
NAMED_HEAD = 'framework = 1\npreset = "spec-kit"\n'
MINE = step("mine", {"step.toml": 'kind = "prompt"\ninstructions = "do.md"\n', "do.md": "Do it.\n"})


def with_named(test):
    """The preset NAMED in place of `spec-kit`, for the test."""
    real = module.layers
    fake = lambda preset="light": NAMED if preset == "spec-kit" else real(preset)
    for where in [module, cli]:
        patcher = mock.patch.object(where, "layers", fake)
        patcher.start()
        test.addCleanup(patcher.stop)


def printed(arguments):
    """What `micold-flow` prints and ends with, in this process."""
    out = io.TextIOWrapper(io.BytesIO(), encoding="utf-8")
    with mock.patch.object(sys, "stdout", out):
        code = cli.main(arguments)
    out.flush()
    return code, out.buffer.getvalue().decode("utf-8")


def reasons(test, files):
    return [m.reason for m in combine(project(test, files)).mistakes]


def lists(result, name):
    return [(s["name"], s["when"]["flow"], s["when"]["labels"], s["when"]["paths"]) for s in action(result, name)["steps"]]


class NamedFlows(unittest.TestCase):
    def setUp(self):
        with_named(self)

    def test_a_list_of_defaults_keeps_the_conditions_of_each_entry(self):
        result = combined(self, {FLOW: NAMED_HEAD})
        self.assertEqual(lists(result, "review"), [("review", "bug", [], []), ("review", "chore", [], ["docs/**"])])
        self.assertEqual(lists(result, "open-pr"), [("open-pr", ["bug", "chore"], [], []), ("open-pr", "plan", ["plan:file"], [])])
        self.assertEqual([s["layer"] for s in action(result, "review")["steps"]], ["preset", "preset"])
        self.assertEqual([s["id"] for s in action(result, "review")["steps"]], ["review/1", "review/2"])

    def test_the_bundle_and_the_frozen_flow_hold_the_flows_in_format_2(self):
        bundle = combined(self, {FLOW: NAMED_HEAD}).bundle
        self.assertEqual((bundle["format"], bundle["preset"], bundle["flows"], bundle["given_up"]),
                         (2, "spec-kit", NAMED["flows"], NAMED["given_up"]))
        self.assertEqual({s["of"] == [] for a in bundle["actions"] for s in a["steps"]}, {True})
        frozen = json.loads(bundle["files"]["flow.json"]["text"])
        self.assertEqual((frozen["format"], frozen["flows"]), (2, NAMED["flows"]))

    def test_an_entry_names_one_flow_or_several(self):
        files = {FLOW: NAMED_HEAD + '[actions.check]\nafter = [{ run = "a", flow = "bug" }, { run = "b", flow = ["bug", "plan"] }]\n'}
        self.assertEqual(lists(combined(self, files), "check"), [("a", "bug", [], []), ("b", ["bug", "plan"], [], [])])

    def test_an_unknown_flow_is_named_with_the_nearest(self):
        flow = NAMED_HEAD + '[actions.check]\nafter = [{ run = "a", flow = "chor" }, { run = "b", flow = ["bug", "plam"] }]\n'
        self.assertEqual(reasons(self, {FLOW: flow}),
                         ['unknown flow "chor", did you mean "chore"?', 'unknown flow "plam", did you mean "plan"?'])

    def test_the_names_count_also_beside_a_replaced_choose_flow(self):
        flow = NAMED_HEAD + '[actions.choose-flow]\nreplace = { run = "x" }\n[actions.check]\nafter = [{ run = "a", flow = "nope" }]\n'
        self.assertEqual(reasons(self, {FLOW: flow}), ['unknown flow "nope"'])

    def test_a_flow_that_is_no_text_is_refused(self):
        for given in ["5", "[]", "[1]", '[""]']:
            flow = HEAD + f'[actions.choose-flow]\nreplace = {{ run = "x" }}\n[actions.check]\nafter = [{{ run = "a", flow = {given} }}]\n'
            with self.subTest(given=given):
                self.assertEqual(reasons(self, {FLOW: flow}), ["flow must be a text or a list of texts"])

    def test_open_pr_is_not_taken_from_every_flow(self):
        wrong = ["open-pr cannot be skipped or replaced for every flow: name the flows in replace.flow"]
        for said in ['skip = "no"', 'replace = { run = "x" }', 'replace = { run = "x", paths = [] }']:
            with self.subTest(said=said):
                self.assertEqual(reasons(self, {FLOW: NAMED_HEAD + f"[actions.open-pr]\n{said}\n"}), wrong)
        for said in ['replace = { run = "x", flow = "bug" }', 'replace = { run = "x", labels = ["a"] }']:
            with self.subTest(said=said):
                self.assertEqual(reasons(self, {FLOW: NAMED_HEAD + f"[actions.open-pr]\n{said}\n"}), [])
        # Under `light` as before.
        self.assertEqual(reasons(self, {FLOW: HEAD + '[actions.open-pr]\nskip = "no"\n'}), ["open-pr cannot be skipped"])
        self.assertEqual(reasons(self, {FLOW: HEAD + '[actions.open-pr]\nreplace = { run = "x" }\n'}), [])

    def test_choose_flow_is_not_skipped_where_flows_have_names(self):
        """`choose` sets the flow back and waits for `choose-flow` to pass: skipped, that would never happen."""
        skip = '[actions.choose-flow]\nskip = "no"\n'
        self.assertEqual(reasons(self, {FLOW: NAMED_HEAD + skip}), ["choose-flow cannot be skipped: the preset has named flows"])
        self.assertEqual(reasons(self, {FLOW: HEAD + skip}), [])

    def test_show_lists_each_flow_with_its_steps_by_their_numbers(self):
        result = combined(self, {FLOW: NAMED_HEAD})
        shown = "\n".join(text.shown(result))
        self.assertEqual([line for line in shown.split("\n") if line.startswith("flow ")], ["flow bug", "flow chore", "flow plan"])
        chore = "\n".join(text.shown(result, "chore"))
        self.assertIn("flow chore\n", chore)
        self.assertNotIn("flow bug", chore)
        self.assertIn("  review (implement)\n    2. review  review  preset  when paths docs/**\n", chore)
        self.assertIn("    1. open-pr  prompt  preset\n", chore)
        plan = "\n".join(text.shown(result, "plan"))
        self.assertIn("  build (implement)\n    nothing\n", plan)
        self.assertIn("    2. open-pr  prompt  preset  when label plan:file", plan)

    def test_show_takes_one_flow_and_json_holds_every_flow(self):
        root = str(project(self, {FLOW: NAMED_HEAD}))
        code, out = printed(["show", "--root", root, "--flow", "bug"])
        self.assertEqual((code, out.startswith("flow bug\n"), "flow chore" in out), (0, True, False))
        code, out = printed(["show", "--root", root, "--json"])
        document = json.loads(out)
        self.assertEqual((code, document["format"], document["flows"]), (0, 2, NAMED["flows"]))
        self.assertEqual(printed(["show", "--root", root, "--flow", "nope"])[0], 2)
        self.assertEqual(printed(["show", "--root", root, "--flow", "bug", "--json"])[0], 2)
        light = str(project(self, {}))
        self.assertEqual(printed(["show", "--root", light, "--flow", "bug"])[0], 2)

    def test_a_project_s_entry_for_one_flow_changes_that_flow_alone(self):
        """US3 scenario 3."""
        def steps(files, flow):
            out = "\n".join(text.shown(combined(self, files), flow))
            # A step has another number beside an entry of another flow, which is not the change.
            return [line.strip().split(". ", 1)[-1] if ". " in line else line.strip() for line in out.split("\n")]

        plain = {FLOW: NAMED_HEAD}
        for name, table in [("replace", 'replace = { run = "lint", flow = "bug" }'),
                            ("before", 'before = [{ run = "lint", flow = "bug" }]'),
                            ("after", 'after = [{ run = "lint", flow = "bug" }]')]:
            changed = {FLOW: NAMED_HEAD + f"[actions.review]\n{table}\n"}
            with self.subTest(part=name):
                self.assertTrue(any(line.startswith("lint  command  project") for line in steps(changed, "bug")))
                for flow in ["chore", "plan"]:
                    self.assertEqual(steps(changed, flow), steps(plain, flow))
        # `skip` takes the steps of every flow, as it did those of the one.
        skipped = {FLOW: NAMED_HEAD + '[actions.review]\nskip = "too small"\n'}
        for flow in NAMED["flows"]:
            self.assertIn("skipped: too small", steps(skipped, flow))

    def test_copy_of_a_preset_step_proposes_its_flows(self):
        root = project(self, {FLOW: NAMED_HEAD})
        code, out = printed(["copy", "build", "--root", str(root), "--as", "mine"])
        self.assertEqual(code, 0)
        self.assertIn('[actions.build]\nreplace = { step = "mine", flow = ["bug", "chore"] }', out)
        code, out = printed(["copy", "open-pr", "--root", str(root), "--as", "pr"])
        self.assertIn('replace = { step = "pr", flow = ["bug", "chore"] }\n# The preset also has it, unchanged, for flow plan with the label plan:file.', out)
        code, out = printed(["copy", "on-red", "--root", str(root)])
        self.assertEqual(code, 2)

    def test_copy_without_a_flow_file_names_the_preset_of_the_step(self):
        code, out = printed(["copy", "build", "--root", str(project(self, {}))])
        self.assertEqual(code, 0)
        self.assertIn('framework = 1\npreset = "light"\n\n[actions.build]\nreplace = { step = "build" }', out)


class Format(unittest.TestCase):
    """Format 2 is written only for what a program from before could not read right."""

    def format_of(self, files):
        return combined(self, files).bundle["format"]

    def test_light_and_a_single_flow_name_stay_format_1(self):
        for files in [{}, {FLOW: HEAD + '[actions.check]\nafter = [{ run = "a", flow = "default" }]\n'}]:
            self.assertEqual(self.format_of(files), 1)

    def test_a_list_of_flows_and_the_new_keys_make_format_2(self):
        listed = {FLOW: HEAD + '[actions.check]\nafter = [{ run = "a", flow = ["default"] }]\n'}
        needs = {FLOW: HEAD + '[actions.build]\nafter = [{ step = "mine" }]\n',
                 **step("mine", {"step.toml": 'kind = "prompt"\ninstructions = "do.md"\nneeds = []\n', "do.md": "Do.\n"})}
        of = {FLOW: HEAD + '[actions.build]\nafter = [{ step = "mine" }]\n',
              **step("mine", {"step.toml": 'kind = "review"\nrubric = "r.md"\nof = ["specs/*/spec.md"]\n', "r.md": "Read.\n"})}
        self.assertEqual(self.format_of(listed), 2)
        self.assertEqual(self.format_of(of), 2)
        self.assertEqual(action(combined(self, of), "build")["steps"][1]["of"], ["specs/*/spec.md"])
        # An empty list states nothing.
        self.assertEqual(self.format_of(needs), 1)
        bundle = combined(self, listed).bundle
        self.assertEqual((bundle["flows"], bundle["given_up"]), ([], {}))


class Keys(unittest.TestCase):
    """`needs` and `of` of a step (contracts/preset.md)."""

    def told(self, toml, content, use="[actions.build]\nafter = [{ step = \"mine\" }]\n"):
        return reasons(self, {FLOW: HEAD + use, **step("mine", {"step.toml": toml, **content})})

    def test_a_key_on_a_kind_that_has_none(self):
        self.assertEqual(self.told('kind = "command"\nrun = "x"\nneeds = ["a"]\n', {}), ["a command cannot state needs"])
        self.assertEqual(self.told('kind = "command"\nrun = "x"\nof = ["a"]\n', {}), ["a command cannot state of"])
        self.assertEqual(self.told('kind = "review"\nrubric = "r.md"\nneeds = ["a"]\n', {"r.md": "r"}), ["a review cannot state needs"])

    def test_of_belongs_to_the_actions_that_are_about_documents(self):
        toml, content = 'kind = "prompt"\ninstructions = "d.md"\nof = ["specs/*/spec.md"]\n', {"d.md": "d"}
        self.assertEqual(self.told(toml, content), [])
        for action_name in ["write-plan", "review-plan"]:
            self.assertEqual(self.told(toml, content, f"[actions.{action_name}]\nafter = [{{ step = \"mine\" }}]\n"), [])
        self.assertEqual(self.told(toml, content, '[actions.check]\nafter = [{ step = "mine" }]\n'), ["of has no use in check"])

    def test_the_value_of_each_is_a_list_of_texts(self):
        self.assertEqual(self.told('kind = "prompt"\ninstructions = "d.md"\nneeds = "a"\n', {"d.md": "d"}), ["needs must be a list of texts"])
        self.assertEqual(self.told('kind = "prompt"\ninstructions = "d.md"\nof = [1]\n', {"d.md": "d"}), ["of must be a list of texts"])


class SpecKit(unittest.TestCase):
    """The preset itself (contracts/preset.md, *Steps*)."""

    EVERY = ["ready", "choose-flow", "plan-for-flow", "review-plan"]
    AFTER = ["open-flow-pr", "triage-red", "on-changes", "on-conflict"]
    DESIGN = ["specify", "clarify", "review-spec", "design-plan", "review-design", "design-tasks", "review-tasks"]
    MILESTONE = ["implement-milestone", "close-spec", "review", "review-milestone"]
    STEPS = {
        "bug": [*EVERY, "fix", "review", *AFTER, "hand-off", "update-epic"],
        "bugfix": [*EVERY, "patch-spec", "review-patch", "fix", "review", *AFTER, "hand-off", "update-epic"],
        "design": [*EVERY, *DESIGN, "review-documents", *AFTER, "hand-off-design"],
        "milestone": [*EVERY, *MILESTONE, *AFTER, "hand-off-milestone", "update-epic"],
        "chore": [*EVERY, "fix", "review-chore", *AFTER, "hand-off", "update-epic"],
        "plan": [*EVERY, "write-epic-plan", "review-epic", "seal-epic", *AFTER, "create-epic-issues"],
    }

    def test_each_flow_has_its_steps_in_their_order(self):
        result = combined(self, speckit_project())
        self.assertEqual(result.bundle["flows"], list(self.STEPS))
        for flow, expected in self.STEPS.items():
            with self.subTest(flow=flow):
                names = [step["name"] for a in result.bundle["actions"] for step in a["steps"] if text.in_flow(step, flow)]
                self.assertEqual(names, expected)

    def test_reviews_run_as_fresh_agents_and_the_writing_in_the_conversation(self):
        result = combined(self, speckit_project())
        steps = [step for a in result.bundle["actions"] for step in a["steps"]]
        for step in steps:
            with self.subTest(step=step["name"]):
                self.assertEqual(step["runs"], "agent" if step["kind"] == "review" else "conversation")
        self.assertEqual([s["name"] for s in steps if s["kind"] == "review"], ["review-plan", "review-patch", "review-spec", "review-design", "review-tasks",
                                                                         "review", "review-chore", "review-milestone", "review-documents",
                                                                         "review-epic"])
        # No model is stated: a step runs with the worker's (research.md R5).
        for agent in json.loads(result.bundle["agents"]).values():
            self.assertNotIn("model", agent)

    def test_every_label_and_contradiction_of_the_spec_is_in_choose_flow(self):
        """FR-003; the fixture is a copy, because no test reads specs/**."""
        table = (FIXTURES / "fr-003.md").read_text(encoding="utf-8").strip().split("\n")
        stated = " ".join((FLOW_ROOT / "steps" / "choose-flow" / "instructions.md").read_text(encoding="utf-8").split())
        for line in table:
            with self.subTest(line=line):
                self.assertIn(" ".join(line.split()), stated)

class Needs(unittest.TestCase):
    """US3, FR-011: the Spec Kit skills come from the project; a missing one refuses the start and the check."""

    NAMES = ["speckit-analyze", "speckit-bugfix-patch", "speckit-bugfix-report", "speckit-bugfix-verify", "speckit-clarify",
             "speckit-converge", "speckit-implement", "speckit-plan", "speckit-specify", "speckit-tasks", "speckit-tdd-plan",
             "speckit-tdd-run", "speckit-tdd-verify"]

    def of(self, missing):
        files = speckit_project()
        for name in missing:
            del files[f".claude/skills/{name}/SKILL.md"]
        return combine(project(self, files)).mistakes

    @staticmethod
    def reason(name):
        return (f'the preset "spec-kit" needs the skill "{name}", which .claude/skills does not have: '
                'see "Install Spec Kit" in docs/user-guide/project-flows.md')

    def test_the_preset_needs_the_skills_of_spec_kit_and_its_two_extensions(self):
        self.assertEqual(needed_skills(), self.NAMES)

    def test_each_missing_skill_is_named_at_the_line_of_preset(self):
        for missing in [self.NAMES, self.NAMES[:1], self.NAMES[1:]]:
            with self.subTest(missing=missing):
                found = self.of(missing)
                self.assertEqual(sorted((m.file, m.line, m.reason) for m in found), [(FLOW, 2, self.reason(name)) for name in missing])
        self.assertEqual(self.of([]), [])

    def test_no_skill_folder_at_all_names_every_skill_in_one_answer(self):
        self.assertEqual(sorted(m.reason for m in combine(project(self, {FLOW: SPEC_KIT})).mistakes), [self.reason(n) for n in self.NAMES])

    def test_a_copied_step_names_the_skill_at_its_own_file(self):
        root = project(self, speckit_project())
        printed(["copy", "patch-spec", "--root", str(root), "--as", "mine"])
        write(root, {FLOW: SPEC_KIT + '[actions.build]\nreplace = { step = "mine", flow = "bugfix" }\n'})
        shutil.rmtree(root / ".claude/skills/speckit-bugfix-report")
        found = combine(root).mistakes
        # The preset's step stays for every other flow, so it is named too.
        own = [m.reason for m in found if m.file == ".micold/flow/steps/mine/step.toml"]
        self.assertEqual([r.split(",")[0] for r in own], ['skill "speckit-bugfix-report" does not exist'])

    def test_the_printed_entry_of_a_step_of_build_keeps_the_rest_of_the_flow(self):
        """`replace` takes the place of every default step of an action, so the printed lines list the others again."""
        flows = [("bugfix", ["patch-spec", "review-patch", "fix"]), ("bug", ["fix"]), ("chore", ["fix"]), ("design", SpecKit.DESIGN),
                 ("milestone", ["implement-milestone", "close-spec"])]
        for source in ["patch-spec", "review-patch", "fix", "specify", "implement-milestone"]:
            for flow, build in flows:
                with self.subTest(source=source, flow=flow):
                    root = project(self, speckit_project())
                    out = printed(["copy", source, "--root", str(root), "--as", "mine"])[1]
                    write(root, {FLOW: SPEC_KIT + out.split("\n\n", 1)[1]})
                    result = combine(root)
                    self.assertEqual(result.mistakes, [])
                    names = {s["id"]: s["name"].removeprefix("micold-flow:") for a in result.bundle["actions"] for s in a["steps"]}
                    stand = Stand(self, bundle=result.bundle)
                    stand.commit()
                    stand.call("at", "plan")
                    stand.call("flow", flow)
                    stand.call("at", "implement")
                    given = [names[i] for i in stand.passes()[0] if i.startswith("build/")]
                    # The copy of a step that the flow has not is not given in it.
                    self.assertEqual(given, ["mine" if name == source else name for name in build])

    def test_a_step_that_needs_skills_keeps_them_frozen_and_stays_in_the_conversation(self):
        bundle = combined(self, speckit_project()).bundle
        step = next(s for a in bundle["actions"] for s in a["steps"] if s["name"] == "patch-spec")
        bugfix = ["speckit-bugfix-patch", "speckit-bugfix-report", "speckit-bugfix-verify"]
        self.assertEqual((step["runs"], sorted(step["skills"])), ("conversation", bugfix))
        for name in self.NAMES:
            self.assertIn(f"skills/{name}/SKILL.md", bundle["files"])

    def test_next_says_to_use_the_frozen_skills(self):
        stand = Stand(self, speckit_project())
        stand.commit()
        stand.call("at", "plan")
        stand.call("flow", "bugfix")
        stand.call("at", "implement")
        said = stand.call("next")[1]
        self.assertIn("patch-spec", said)
        self.assertIn("`task-flow:speckit-bugfix-report`", said)


if __name__ == "__main__":
    if sys.argv[1:] == ["record"]:
        class _Recording(unittest.TestCase):
            def runTest(self):
                for name, files in PROJECTS.items():
                    (ANSWERS / name).mkdir(parents=True, exist_ok=True)
                    for file, text in answers(self, files).items():
                        (ANSWERS / name / file).write_bytes(text.encode("utf-8"))

        unittest.TextTestRunner().run(_Recording())
    else:
        unittest.main()
