"""The plugin's manifest and the seed layout that the images hold (specs/3060-project-flows/research.md, R2)."""

import json
import os
import re
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

FLOW = Path(__file__).resolve().parent.parent


def manifest():
    return json.loads((FLOW / ".claude-plugin" / "plugin.json").read_text(encoding="utf-8"))


def application_version():
    """`version` of `[workspace.package]`: the only line of the root manifest that starts with it."""
    cargo = (FLOW.parent / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "([^"]+)"$', cargo, re.MULTILINE).group(1)


class Manifest(unittest.TestCase):
    def test_the_version_is_the_applications(self):
        self.assertEqual(manifest()["version"], application_version())

    def test_the_plugin_is_named_micold_flow(self):
        self.assertEqual(manifest()["name"], "micold-flow")


class Seed(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.seed = Path(scratch.name) / "seed"
        subprocess.run([FLOW / "seed.sh", self.seed], check=True)
        # A read-only folder cannot be emptied by the clean-up.
        self.addCleanup(subprocess.run, ["chmod", "-R", "u+w", self.seed], check=True)
        self.plugin = self.seed / "cache" / "micold" / "micold-flow" / application_version()

    def test_the_plugin_stands_in_the_folder_of_its_version(self):
        for name in [".claude-plugin/plugin.json", "skills/run-flow/SKILL.md", "micold_flow/__init__.py", "steps/ready/step.toml",
                     "presets/light.toml", "bin/micold-flow"]:
            self.assertEqual((self.plugin / name).read_bytes(), (FLOW / name).read_bytes(), name)
        self.assertTrue(os.access(self.plugin / "bin" / "micold-flow", os.X_OK))

    def test_tests_and_build_files_stay_out(self):
        names = {path.name for path in self.plugin.rglob("*")}
        self.assertFalse(names & {"tests", "seed.sh", "action.yml", "__pycache__"}, names)

    def test_the_marketplace_leads_to_the_plugin(self):
        known = json.loads((self.seed / "known_marketplaces.json").read_text(encoding="utf-8"))
        self.assertIn("micold", known)
        marketplace = self.seed / "marketplaces" / "micold"
        listed = json.loads((marketplace / ".claude-plugin" / "marketplace.json").read_text(encoding="utf-8"))
        self.assertEqual(listed["name"], "micold")
        self.assertEqual([plugin["name"] for plugin in listed["plugins"]], ["micold-flow"])
        self.assertEqual(listed["plugins"][0]["version"], application_version())

    def test_nobody_can_write_and_everybody_can_read(self):
        for path in [self.seed, *self.seed.rglob("*")]:
            mode = stat.S_IMODE(os.lstat(path).st_mode)
            self.assertFalse(mode & 0o222, f"{path}: {mode:o}")
            self.assertEqual(mode & 0o444, 0o444, f"{path}: {mode:o}")
            if path.is_dir():
                self.assertEqual(mode & 0o111, 0o111, f"{path}: {mode:o}")


if __name__ == "__main__":
    unittest.main()
