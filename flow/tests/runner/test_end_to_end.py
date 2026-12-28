"""The commands from a project's files to the end of the flow, as a script would drive them."""

import json
import re
import subprocess
import unittest
from pathlib import Path

from ..support import RUBRIC, project
from .stand import Stand, flow

PROGRAM = Path(__file__).resolve().parents[2] / "bin" / "micold-flow"
PROJECT = flow("""
[actions.check]
replace = { run = "test -e work.txt" }
[actions.review]
replace = { step = "review" }
after = [{ step = "licences" }]
""", ("review", {**RUBRIC, "step.toml": RUBRIC["step.toml"] + 'harness.model = "claude-sonnet-5"\nharness.effort = "high"\nharness.tools = ["Read"]\n'}),
    ("licences", {"step.toml": 'kind = "command"\nrun = "sh $MICOLD_FLOW_STEP/check.sh"\n', "check.sh": "exit 0\n"}))


class EndToEnd(unittest.TestCase):
    def call(self, *arguments, root=None, environment=None):
        done = subprocess.run([PROGRAM, *arguments], cwd=root, env=environment, capture_output=True, check=False)
        self.assertEqual((done.returncode, done.stderr), (0, b""), arguments)
        return done.stdout.decode()

    def driven(self, files):
        """The names in the order the steps were given, and those in the order `show` prints, by action."""
        root = project(self, files)
        bundle = json.loads(self.call("combine", "--json", "--commit", "abc", root=root))
        stand = Stand(self, bundle=bundle)
        environment = stand.environment()
        given = []
        for column in [None, "implement", "done"]:
            if column:
                self.call("at", column, environment=environment)
            while True:
                answer = self.call("next", environment=environment)
                found = re.match(r"step (\S+) \((\w+)\): (.*)\n", answer)
                if not found:
                    break
                step, kind, name = found.groups()
                given.append((step.split("/")[0], name))
                if name == "build":
                    stand.commit()
                if kind == "command":
                    self.call("run", step, environment=environment)
                elif kind == "review":
                    self.call("begin", step, environment=environment)
                    self.call("verdict", step, "clean", environment=environment)
                else:
                    self.call("done", step, environment=environment)
        self.assertTrue(answer.startswith("action done: hand-off\n"), answer)
        shown, action = [], None
        for line in self.call("show", root=root).splitlines():
            found = re.match(r"  \d+\. (.*?)  ", line)
            if found:
                shown.append((action, found[1]))
            else:
                action = line.split(" ")[0]
        return given, [step for step in shown if not step[0].startswith("on-")]

    def test_the_preset(self):
        given, shown = self.driven({})
        self.assertEqual(given, shown)
        self.assertEqual([name for _, name in given], ["ready", "write-plan", "build", "review", "open-pr", "hand-off"])

    def test_a_project_with_a_command_a_review_and_a_step_after_it(self):
        given, shown = self.driven(PROJECT)
        self.assertEqual(given, shown)
        self.assertEqual(given[3:6], [("check", "test -e work.txt"), ("review", "review"), ("review", "licences")])


if __name__ == "__main__":
    unittest.main()
