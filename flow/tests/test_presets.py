"""The presets (specs/3062-spec-kit-preset/contracts/preset.md): what `light` gives, and what a preset with named flows gives.

`tests/bundles/light-answers/` holds what the program answered before the second preset came. It is never recorded anew for
a change of the framework: a test that fails there means that a project of `light` gets something else now (SC-006)."""

import os
import subprocess
import sys
import unittest
from pathlib import Path

from micold_flow.combine import combine
from micold_flow.files import RELEASE

from .runner.stand import Stand
from .support import FLOW, HEAD, WORKER, project, step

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


class Light(unittest.TestCase):
    """FR-001, SC-006: a project of `light`, and one without files, get what they got before."""

    def test_the_answers_are_those_from_before_byte_for_byte(self):
        for name, files in PROJECTS.items():
            for file, text in answers(self, files).items():
                with self.subTest(project=name, file=file):
                    self.assertEqual(text, (ANSWERS / name / file).read_bytes().decode("utf-8"))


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
