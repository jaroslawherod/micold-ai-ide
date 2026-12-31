"""FR-010, FR-008, FR-006: the preset `spec-kit` is for any project with Spec Kit, leaves merging and CI to the runtime
and stays well inside the limits."""

import json
import re
import unittest
from pathlib import Path

from micold_flow import combine as module
from micold_flow.combine import combine, compact, filled_size

from .support import FLOW, combined, project

FLOW_ROOT = Path(__file__).resolve().parent.parent
FIXTURES = FLOW_ROOT / "tests" / "fixtures"
SPEC_KIT = 'framework = 1\npreset = "spec-kit"\n'


def preset_steps():
    """The names of the steps that the preset `spec-kit` uses."""
    actions = module.layers("spec-kit")["preset"]
    return sorted({entry["step"] for parts in actions.values() for part in parts.values() for entry in module.listed(part)})


def step_files():
    """Each file of each step of the preset, and the preset itself."""
    yield FLOW_ROOT / "presets" / "spec-kit.toml"
    for name in preset_steps():
        yield from sorted((FLOW_ROOT / "steps" / name).iterdir())


def needed_skills():
    """The skills that the steps of the preset say they need."""
    return sorted({skill for path in step_files() if path.name == "step.toml"
                   for found in re.findall(r"^needs = \[(.*)\]$", path.read_text(encoding="utf-8"), re.M)
                   for skill in re.findall(r'"([^"]+)"', found)})


def speckit_project(files=None):
    """A project that states the preset and has the skills it needs."""
    skills = {f".claude/skills/{name}/SKILL.md": f"---\nname: {name}\n---\n" for name in needed_skills()}
    return {FLOW: SPEC_KIT, **skills, **(files or {})}


# What belongs to this repository and to no other. The framework's own names, `micold-flow` and `MICOLD_FLOW_…`, stay.
OWN = [r"micold(?!-flow)(?!_FLOW)", r"\bmise\b", r"\bcargo\b", r"\brust\b", r"\bclippy\b", r"\bcrates/", r"\bapps/", r"\bjest\b", r"\bpnpm\b",
       r"\bplaywright\b", r"scripts/", r"speckit-autopilot", r"\bautopilot\b", r"ui-review", r"ui-design", r"target-shared", r"\bi18n\b",
       r"\.rs\b", r"docs/user-guide", r"docs/development", r"origin/main", r"\bgpui\b", r"release-please", r"CLAUDE\.md"]

# What only the owner or the runtime does (FR-008).
NOT_THE_WORKERS = r"(?i)\b(merge (it|the pull request)|auto-merge|approve|wait (for|until)\b[^.]*\b(ci|checks?|green))\b"


class General(unittest.TestCase):
    def test_the_preset_names_nothing_of_one_repository(self):
        for path in step_files():
            text = path.read_text(encoding="utf-8")
            for pattern in OWN:
                found = re.search(pattern, text, 0 if "FLOW" in pattern else re.I)
                with self.subTest(file=str(path.relative_to(FLOW_ROOT)), pattern=pattern):
                    self.assertIsNone(found, found and text[max(0, found.start() - 40):found.end() + 40])

    def test_no_text_tells_to_merge_approve_or_wait_for_ci(self):
        for path in step_files():
            for sentence in re.split(r"(?<=[.!?:;])\s+|\n(?=\s*(?:[-#|]|\d\.))", path.read_text(encoding="utf-8")):
                if re.search(NOT_THE_WORKERS, sentence) and not re.search(r"(?i)\b(not|never|no)\b", sentence):
                    self.fail(f"{path.relative_to(FLOW_ROOT)}: {sentence}")

    def test_the_preset_is_within_half_of_each_limit(self):
        result = combined(self, speckit_project())
        bundle = result.bundle
        self.assertLessEqual(len(bundle["files"]), module.MOST_FILES // 2)
        self.assertLessEqual(len(compact(bundle).encode("utf-8")), module.MOST_BYTES // 2)
        prompt = filled_size(bundle["worker_prompt"]["text"], None) + len(bundle["index"].encode("utf-8"))
        self.assertLessEqual(prompt, module.MOST_PROMPT // 2)
        self.assertLessEqual(len(bundle["agents"].encode("utf-8")), module.MOST_AGENTS // 2)


class Proof(unittest.TestCase):
    """FR-006: each point of an old rubric is in a rubric of the preset, or research.md R12 says why not."""

    def test_each_point_of_the_old_rubrics_has_its_place(self):
        points = json.loads((FIXTURES / "rubric-points.json").read_text(encoding="utf-8"))
        dropped = points.pop("r12")
        self.assertTrue(points)
        for old, entries in points.items():
            self.assertTrue(entries, old)
            for entry in entries:
                with self.subTest(rubric=old, point=entry["point"]):
                    if "r12" in entry:
                        self.assertIn(entry["r12"], dropped)
                        continue
                    self.assertIn(entry["step"], preset_steps())
                    rubric = (FLOW_ROOT / "steps" / entry["step"] / "rubric.md").read_text(encoding="utf-8")
                    self.assertIn(entry["text"], " ".join(rubric.split()))


if __name__ == "__main__":
    unittest.main()
