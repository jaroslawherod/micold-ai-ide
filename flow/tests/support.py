"""Projects made for a test."""

import tempfile
from pathlib import Path
from unittest import mock

from micold_flow.combine import combine

HEAD = 'framework = 1\npreset = "light"\n'
FLOW = ".micold/flow/flow.toml"
WORKER = ".micold/prompts/worker.md"
RUBRIC = {"step.toml": 'kind = "review"\nrubric = "rubric.md"\n', "rubric.md": "Read the diff.\n"}


def write(root, files):
    for name, text in files.items():
        path = Path(root) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode() if isinstance(text, str) else text)


def step(name, files):
    return {f".micold/flow/steps/{name}/{file}": text for file, text in files.items()}


def project(test, files):
    scratch = tempfile.TemporaryDirectory()
    test.addCleanup(scratch.cleanup)
    write(scratch.name, files)
    return Path(scratch.name)


def combined(test, files, **options):
    """The result for a project of these files, which has no mistake."""
    result = combine(project(test, files), **options)
    test.assertEqual([m.reason for m in result.mistakes], [])
    return result


def action(result, name):
    return next(a for a in result.bundle["actions"] if a["action"] == name)


def opens_the_hand_off(test):
    """Until the hand-off runs as the flow says, no project can change it; this test needs one that does."""
    patch = mock.patch("micold_flow.combine.FIXED", frozenset())
    patch.start()
    test.addCleanup(patch.stop)
