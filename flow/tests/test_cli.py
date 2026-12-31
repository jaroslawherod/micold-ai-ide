"""The commands of contracts/commands.md, as a developer calls them."""

import json
import os
import subprocess
import sys
import tomllib
import unittest
from pathlib import Path

from micold_flow.combine import layers

from .support import FLOW, HEAD, RUBRIC, WORKER, project, step, write
from .test_general import SPEC_KIT, speckit_project

FLOW_FOLDER = Path(__file__).resolve().parent.parent
MISTAKE = {FLOW: HEAD + '[actions.chek]\nskip = "x"\n'}
TEXT = '.micold/flow/flow.toml:3: unknown action "chek", did you mean "check"?\n'
MINE = {FLOW: HEAD + '[actions.review]\nreplace = { step = "mine" }\n', **step("mine", RUBRIC)}


def call(root, *arguments, code=None):
    """Exit code, output and errors. A socket in the program ends it."""
    program = "import socket, sys\ndef no(*a, **k): sys.exit('a socket was opened')\nsocket.socket = no\n"
    program += code or "from micold_flow.cli import main\nsys.exit(main(sys.argv[1:]))"
    environment = {"PYTHONPATH": str(FLOW_FOLDER), "PYTHONDONTWRITEBYTECODE": "1", "PATH": os.environ["PATH"], "LC_ALL": "C"}
    done = subprocess.run([sys.executable, "-c", program, *arguments], cwd=root, env=environment, capture_output=True, check=False)
    return done.returncode, done.stdout.decode(), done.stderr.decode()


class Check(unittest.TestCase):
    def test_correct_files(self):
        self.assertEqual(call(project(self, MINE), "check")[:2], (0, ""))

    def test_a_mistake_from_the_folder_and_with_root(self):
        root = project(self, MISTAKE)
        self.assertEqual(call(root, "check")[:2], (1, TEXT))
        self.assertEqual(call("/", "check", "--root", str(root))[:2], (1, TEXT))

    def test_the_module_can_be_run(self):
        root = project(self, MISTAKE)
        code = "import runpy; sys.argv = ['micold-flow', 'check']; runpy.run_module('micold_flow', run_name='__main__')"
        self.assertEqual(call(root, code=code)[:2], (1, TEXT))

    def test_a_module_of_the_checkout_does_not_take_the_place_of_pythons(self):
        root = project(self, {**MISTAKE, "argparse.py": "raise SystemExit(7)\n", "micold_flow/__init__.py": "raise SystemExit(7)\n"})
        environment = {"PYTHONPATH": str(FLOW_FOLDER), "PYTHONDONTWRITEBYTECODE": "1", "PATH": os.environ["PATH"]}
        # As docs/user-guide/project-flows.md says.
        done = subprocess.run([sys.executable, "-P", "-m", "micold_flow", "check"], cwd=root, env=environment, capture_output=True, check=False)
        self.assertEqual((done.returncode, done.stdout.decode()), (1, TEXT))

    def test_warnings_and_what_only_micold_can_know(self):
        files = {**MINE, **step("old", RUBRIC)}
        files[".micold/flow/steps/mine/step.toml"] += 'env = ["TRACKER_URL"]\n'
        self.assertEqual(call(project(self, files), "check")[:2], (
            0, "warning: .micold/flow/steps/old: no action uses this step\nnot verified: a worker needs the variable TRACKER_URL\n"))

    def test_what_cannot_run(self):
        root = project(self, {})
        for arguments in [[], ["chek"], ["check", "--root", "nosuch"], ["check", "--nosuch"]]:
            code, out, errors = call(root, *arguments)
            self.assertEqual((code, out), (2, ""), arguments)
            self.assertNotEqual(errors, "")
            self.assertNotIn("Traceback", errors)

    @unittest.skipIf(os.geteuid() == 0, "root reads every file")
    def test_a_file_that_cannot_be_read(self):
        root = project(self, MINE)
        os.chmod(root / FLOW, 0)
        self.assertEqual(call(root, "check")[:2], (2, ""))


class Show(unittest.TestCase):
    def test_each_action_with_its_steps_layers_conditions_and_skips(self):
        flow = HEAD + ('[actions.check]\nreplace = { run = "make test" }\n[actions.build]\nafter = [{ step = "mine", paths = ["a/**", "b"], '
                       'labels = ["docs"], flow = "default" }]\n[actions.review]\nskip = "too small"\n')
        code, out, _ = call(project(self, {FLOW: flow, **step("mine", RUBRIC)}), "show")
        self.assertEqual(code, 0)
        self.assertIn("""\
build (implement)
  1. build  prompt  preset
  2. mine  review  project  when paths a/**, b; label docs; flow default
check (implement)
  1. make test  command  project
review (implement)
  skipped: too small
open-pr (implement)
""", out)
        self.assertIn("prepare (todo)\n  nothing\n", out)

    def test_a_default_that_stands_in(self):
        flow = HEAD + '[actions.review]\nreplace = { run = "x", labels = ["docs"] }\n'
        self.assertIn("  1. x  command  project  when label docs\n  2. review  review  preset  when step 1 does not apply\n",
                      call(project(self, {FLOW: flow}), "show")[1])

    def test_a_replacing_worker_text(self):
        _, out, _ = call(project(self, {WORKER: "<!-- micold: replace -->\nYou work.\n"}), "show")
        self.assertTrue(out.startswith(".micold/prompts/worker.md replaces the worker's instructions: only hand-off runs.\nhand-off (done)\n"), out)

    def test_json(self):
        root = project(self, MINE)
        shown = json.loads(call(root, "show", "--json")[1])
        self.assertEqual(shown["actions"], json.loads(call(root, "combine", "--json")[1])["actions"])
        self.assertEqual(shown["worker_prompt"], "none")

    def test_a_mistake(self):
        self.assertEqual(call(project(self, MISTAKE), "show")[:2], (1, TEXT))
        shown = json.loads(call(project(self, MISTAKE), "show", "--json")[1])
        self.assertEqual(shown["mistakes"][0]["line"], 3)


class Copy(unittest.TestCase):
    def test_a_copy_changes_nothing_until_it_is_used(self):
        root = project(self, {})
        before = call(root, "show")
        code, out, _ = call(root, "copy", "review")
        self.assertEqual(code, 0)
        self.assertEqual(call(root, "show")[1].replace("warning: .micold/flow/steps/review: no action uses this step\n", ""), before[1])
        self.assertEqual(call(root, "check")[:2], (0, "warning: .micold/flow/steps/review: no action uses this step\n"))
        # The lines it prints put the copy in use.
        lines = out.split("\n\n", 1)[1]
        self.assertEqual(tomllib.loads(lines)["actions"], {"review": {"replace": {"step": "review"}}})
        write(root, {FLOW: lines})
        self.assertEqual(call(root, "check")[:2], (0, ""))
        self.assertIn("review  review  project", call(root, "show")[1])

    def test_with_a_flow_file_only_the_line_is_printed(self):
        out = call(project(self, {FLOW: HEAD}), "copy", "micold-flow:build", "--as", "our-build")[1]
        self.assertIn('[actions.build]\nreplace = { step = "our-build" }\n', out)
        self.assertNotIn("framework", out)

    def test_every_default_step_can_be_copied_and_used(self):
        of_light = {entry["step"] for parts in layers("light")["preset"].values() for entry in parts.values()}
        for source in sorted((FLOW_FOLDER / "steps").iterdir()):
            head = HEAD if source.name in of_light else SPEC_KIT
            root = project(self, {**speckit_project(), FLOW: head})
            _, out, _ = call(root, "copy", source.name)
            write(root, {FLOW: head + out.split("\n\n", 1)[1]})
            self.assertEqual(call(root, "check")[:2], (0, ""), source.name)

    def test_nothing_is_overwritten(self):
        root = project(self, step("review", {"mine.txt": "x"}))
        code, out, _ = call(root, "copy", "review")
        self.assertEqual((code, out), (1, ".micold/flow/steps/review is there already: nothing was written\n"))
        self.assertEqual([p.name for p in (root / ".micold/flow/steps/review").iterdir()], ["mine.txt"])

    def test_a_link_is_not_followed(self):
        root = project(self, {"other/x": ""})
        os.symlink("other", root / ".micold")
        self.assertEqual(call(root, "copy", "review")[0], 1)
        self.assertEqual([p.name for p in (root / "other").iterdir()], ["x"])

    def test_no_such_default_step_and_no_name(self):
        root = project(self, {})
        for arguments in [["reviw"], ["../steps"], ["review", "--as", "../x"], ["review", "--as", "Big"], []]:
            self.assertEqual(call(root, "copy", *arguments)[:2], (2, ""), arguments)
        self.assertEqual(list(root.iterdir()), [])


class Combine(unittest.TestCase):
    def test_the_bundle_of_correct_files(self):
        root = project(self, MINE)
        code, out, _ = call(root, "combine", "--json", "--commit", "c0ffee", "--project", "shop")
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(out)["commit"], "c0ffee")

    def test_text_that_is_not_ascii_in_a_plain_locale(self):
        out = call(project(self, {WORKER: "nö\n"}), "combine", "--json")[1]
        self.assertIn("nö", out)

    def test_mistakes(self):
        code, out, _ = call(project(self, MISTAKE), "combine", "--json")
        self.assertEqual((code, json.loads(out)), (1, {"format": 1, "mistakes": [
            {"file": FLOW, "line": 3, "where": "chek", "reason": 'unknown action "chek", did you mean "check"?'}]}))

    def test_the_variables_of_a_worker(self):
        files = {**MINE, "names": "OTHER\n"}
        files[".micold/flow/steps/mine/step.toml"] += 'env = ["TRACKER_URL"]\n'
        root = project(self, files)
        code, out, _ = call(root, "combine", "--json", "--variables", "names")
        self.assertEqual((code, json.loads(out)["mistakes"][0]["reason"]), (1, 'a worker has no variable "TRACKER_URL"'))
        write(root, {"names": "OTHER\nTRACKER_URL\n"})
        self.assertEqual(call(root, "combine", "--json", "--variables", "names")[0], 0)
        self.assertEqual(call(root, "combine", "--json", "--variables", "none")[0], 2)


if __name__ == "__main__":
    unittest.main()
