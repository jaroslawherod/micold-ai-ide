"""Each row of contracts/flow-files.md, *Mistakes*: a project in mistakes/<row>/ and what `check` prints for it."""

import os
import unittest
from pathlib import Path

from micold_flow.combine import combine
from micold_flow.files import RELEASE
from micold_flow.text import report

from .support import FLOW, HEAD, RUBRIC, WORKER, opens_the_hand_off, project, step

ROWS = Path(__file__).parent / "mistakes"
AGENTS_LIMIT, PROMPT_LIMIT, MIB = 122880, 98304, 1048576


class Rows(unittest.TestCase):
    def test_each_row(self):
        rows = sorted(path for path in ROWS.iterdir() if path.is_dir())
        self.assertGreater(len(rows), 30)
        for row in rows:
            with self.subTest(row.name):
                expected = (row / "expected.txt").read_text(encoding="utf-8").replace("{release}", RELEASE)
                result = combine(row)
                self.assertEqual("".join(line + "\n" for line in report(result)), expected)
                self.assertIsNone(result.bundle)


def reasons(test, files, **options):
    return [(m.file, m.reason) for m in combine(project(test, files), **options).mistakes]


class Hostile(unittest.TestCase):
    """What no person writes, and what must still be a mistake with a file and not a crash."""

    def test_a_link_above_the_files_is_named_once(self):
        root = project(self, {"other/flow/flow.toml": HEAD})
        os.symlink("other", root / ".micold")
        self.assertEqual([(m.file, m.reason) for m in combine(root).mistakes], [(".micold", "a link reaches outside the step's folder")])

    def test_a_step_that_is_a_link_and_is_used_twice(self):
        root = project(self, {FLOW: REPLACED + 'after = [{ step = "mine" }]\n', "other/step.toml": "", ".micold/flow/steps/x/y": ""})
        os.symlink("../../../other", root / ".micold/flow/steps/mine")
        self.assertEqual([m.file for m in combine(root).mistakes], [".micold/flow/steps/mine"])

    def test_a_missing_step_is_named_at_each_line(self):
        found = combine(project(self, {FLOW: REPLACED + 'after = [{ step = "mine" }]\n'})).mistakes
        self.assertEqual([m.line for m in found], [4, 5])

    def test_a_version_that_is_no_number(self):
        for value in ['"1"', "true", "1.0"]:
            self.assertEqual(reasons(self, {FLOW: f'framework = {value}\npreset = "light"\n'}), [(FLOW, "framework must be a whole number")])

    def test_a_name_that_is_not_utf_8(self):
        root = project(self, {FLOW: REPLACED, **step("mine", RUBRIC)})
        with open(os.fsencode(root / ".micold/flow/steps/mine") + b"/\xff", "wb"):
            pass
        self.assertEqual([(m.file, m.reason) for m in combine(root).mistakes],
                         [(".micold/flow/steps/mine/?", "has a name that is not UTF-8")])

    def test_a_folder_of_steps_with_a_name_that_is_not_utf_8(self):
        root = project(self, {FLOW: HEAD + '[actions.check]\nafter = [{ step = "minee" }]\n', **step("x", RUBRIC)})
        os.mkdir(os.fsencode(root / ".micold/flow/steps") + b"/mine\xff")
        result = combine(root)
        self.assertEqual(report(result), [
            '.micold/flow/flow.toml:4: step "minee" does not exist, did you mean "mine?"?',
            "warning: .micold/flow/steps/mine?: no action uses this step", "warning: .micold/flow/steps/x: no action uses this step"])

    def test_files_that_are_not_utf_8(self):
        toml = RUBRIC["step.toml"] + 'harness.mcp = ["t"]\n'
        servers = '{"mcpServers": {"t": {"command": "t"}}}'
        good = {FLOW: REPLACED, WORKER: "x", ".mcp.json": servers, **step("mine", {**RUBRIC, "step.toml": toml})}
        self.assertEqual(reasons(self, good), [])
        folder = ".micold/flow/steps/mine/"
        for file, line, reason in [(FLOW, None, "is not UTF-8 text"), (WORKER, None, "is not UTF-8 text"), (".mcp.json", None, "is not UTF-8 text"),
                                   (folder + "step.toml", None, "is not UTF-8 text"),
                                   (folder + "rubric.md", 2, 'file "rubric.md" is not UTF-8 text')]:
            found = combine(project(self, {**good, file: b"\xff"})).mistakes
            at = folder + "step.toml" if file.endswith("rubric.md") else file
            self.assertEqual((found[0].file, found[0].line, found[0].reason), (at, line, reason))

    def test_a_number_python_does_not_read(self):
        number = "9" * 5000
        reason = "not valid TOML: a number has more than 4300 digits"
        found = combine(project(self, {FLOW: f'# {number}\nx = "{number}"\ny = [\n  {number},\n]\nz = {number}\n'})).mistakes
        self.assertEqual([(m.file, m.line, m.reason) for m in found], [(FLOW, 4, reason)])
        files = {FLOW: REPLACED, **step("mine", {**RUBRIC, "step.toml": RUBRIC["step.toml"] + f"harness.minutes = {number}\n"})}
        self.assertEqual([(m.file, m.line, m.reason) for m in combine(project(self, files)).mistakes], [(".micold/flow/steps/mine/step.toml", 3, reason)])
        # Python reads these, and does not write them: no text could name them.
        for number in ["0x" + "f" * 4000, "0o" + "7" * 5000, "0b" + "1" * 15000]:
            for line, content in [(1, f'framework = {number}\npreset = "light"\n'), (2, f"framework = 1\npreset = {number}\n"),
                                  (4, HEAD + f"[actions.review]\nafter = [{{ run = 'x', flow = {number} }}]\n")]:
                self.assertEqual([(m.file, m.line, m.reason) for m in combine(project(self, {FLOW: content})).mistakes], [(FLOW, line, reason)])
            for line, content in [(1, f"kind = {number}\n"), (3, RUBRIC["step.toml"] + f"harness.effort = {number}\n")]:
                files = {FLOW: REPLACED, **step("mine", {**RUBRIC, "step.toml": content})}
                self.assertEqual([(m.line, m.reason) for m in combine(project(self, files)).mistakes], [(line, reason)])

    def test_the_largest_number_that_can_be_written(self):
        found = combine(project(self, {FLOW: f'framework = {"9" * 4300}\npreset = "light"\n'})).mistakes
        self.assertTrue(found[0].reason.startswith("needs version 999"), found)

    def test_what_a_tool_is_limited_to_may_hold_brackets(self):
        names = r"""['Edit(app/(marketing)/**)', 'Bash(python3 -c "f()")', 'Bash(echo \))', 'Read']"""
        text = f"kind = 'prompt'\ninstructions = 'rubric.md'\nharness.tools = {names}\n"
        self.assertEqual(reasons(self, {FLOW: REPLACED, **step("mine", {**RUBRIC, "step.toml": text})}), [])
        for name in ["Read(a)(b)", "Read(a),Write(b)", "Read(a) Write(b)", "Read((a)", "Read(a))", "Read()", "Read(a"]:
            text = f"kind = 'prompt'\ninstructions = 'rubric.md'\nharness.tools = ['{name}']\n"
            found = reasons(self, {FLOW: REPLACED, **step("mine", {**RUBRIC, "step.toml": text})})
            self.assertEqual([reason for _, reason in found], [f'"{name}" is not the name of a tool'])
        text = RUBRIC["step.toml"] + "harness.tools = ['Edit(app/(marketing)/**)']\n"
        found = reasons(self, {FLOW: REPLACED, **step("mine", {**RUBRIC, "step.toml": text})})
        self.assertEqual([reason for _, reason in found], ['a review cannot have the editing tool "Edit(app/(marketing)/**)"'])

    def test_servers_that_another_reader_would_refuse(self):
        files = {FLOW: REPLACED, **step("mine", {**RUBRIC, "step.toml": RUBRIC["step.toml"] + 'harness.mcp = ["t"]\n'})}
        for value in ["NaN", '"\\ud800"']:
            found = reasons(self, {**files, ".mcp.json": '{"mcpServers": {"t": {"command": %s}}}' % value})
            self.assertEqual(found[0][0], ".mcp.json")
            self.assertTrue(found[0][1].startswith("not valid JSON: "), found)


REPLACED = HEAD + '[actions.review]\nreplace = { step = "mine" }\n'


class Limits(unittest.TestCase):
    def test_minutes_at_both_ends(self):
        opens_the_hand_off(self)
        for action, minutes in [("check", 1), ("check", 120), ("hand-off", 1), ("hand-off", 30)]:
            files = {FLOW: HEAD + f'[actions.{action}]\nreplace = {{ step = "mine" }}\n',
                     **step("mine", {"step.toml": f'kind = "command"\nrun = "x"\nharness.minutes = {minutes}\n'})}
            self.assertEqual(reasons(self, files), [], (action, minutes))

    def test_a_file_above_256_kib(self):
        files = {FLOW: REPLACED, **step("mine", {**RUBRIC, "data": "x" * 262145})}
        self.assertEqual(reasons(self, files), [(".micold/flow/steps/mine/data", "is larger than 256 KiB")])

    def test_more_than_200_files(self):
        def count(more):
            return {FLOW: REPLACED, **step("mine", {**RUBRIC, **{f"f{n}": "" for n in range(more)}})}
        result = combine(project(self, count(0)))
        room = 200 - len(result.bundle["files"])
        self.assertEqual(reasons(self, count(room)), [])
        self.assertEqual(reasons(self, count(room + 1)), [(FLOW, "the flow is larger than 200 files")])

    def test_the_bundle_above_1_mib_though_the_files_are_not(self):
        def files(quote):
            return {FLOW: REPLACED, **step("mine", {**RUBRIC, **{f"f{n}": quote * 200000 for n in range(4)}})}
        self.assertEqual(reasons(self, files("x")), [])
        # Each quote takes two bytes in the bundle.
        self.assertEqual(reasons(self, files('"')), [(FLOW, "the flow is larger than 1 MiB")])

    def test_the_bundle_exactly_at_1_mib(self):
        def files(last):
            return {FLOW: REPLACED, **step("mine", {**RUBRIC, **{f"f{n}": "x" * 250000 for n in range(4)}, "last": "x" * last})}
        room = MIB - len(combine(project(self, files(0))).text().encode())
        self.assertEqual(len(combine(project(self, files(room))).text().encode()), MIB)
        self.assertEqual(reasons(self, files(room + 1)), [(FLOW, "the flow is larger than 1 MiB")])

    def test_the_system_prompt(self):
        for flow in [{}, {FLOW: HEAD}]:
            index = len(combine(project(self, {WORKER: "x", **flow})).bundle["index"].encode())
            room = PROMPT_LIMIT - index
            self.assertEqual(reasons(self, {WORKER: "é" * (room // 2) + "x" * (room % 2), **flow}), [])
            self.assertEqual(reasons(self, {WORKER: "x" * (room + 1), **flow}),
                             [(WORKER, "the worker's instructions are 98305 bytes with the flow's index, at most 98304")])

    def test_the_system_prompt_without_a_text_of_the_project(self):
        entries = ", ".join(f'{{ run = "echo {n} {"x" * 900}" }}' for n in range(110))
        found = reasons(self, {FLOW: HEAD + f"[actions.check]\nafter = [{entries}]\n"})
        self.assertEqual([file for file, _ in found], [FLOW])
        self.assertRegex(found[0][1], r"^the worker's instructions are \d+ bytes with the flow's index, at most 98304$")

    def test_a_project_name_counts_in_the_system_prompt(self):
        text = "x" * 90000 + "{{project}}" * 100
        self.assertEqual(reasons(self, {WORKER: text}), [])
        self.assertEqual(len(reasons(self, {WORKER: text}, project="p" * 100)), 1)

    def test_the_rule_on_failed_checks_counts_as_long_as_it_can_be(self):
        text = "x" * 90000 + "{{fix_rule}}"
        self.assertEqual(reasons(self, {WORKER: text}), [])
        self.assertEqual(len(reasons(self, {WORKER: text + "{{ fix_rule }}" * 20})), 1)

    def test_the_agents(self):
        def files(mine, other=""):
            flow = REPLACED + 'after = [{ step = "other" }]\n'
            return {FLOW: flow, **step("mine", {**RUBRIC, "rubric.md": mine}), **step("other", {**RUBRIC, "rubric.md": other or "x"})}
        size = len(combine(project(self, files("x"))).bundle["agents"].encode())
        room = AGENTS_LIMIT - size + 1
        result = combine(project(self, files("x" * room)))
        self.assertEqual(result.mistakes, [])
        self.assertEqual(len(result.bundle["agents"].encode()), AGENTS_LIMIT)
        found = reasons(self, files("x" * room, "yy"))
        self.assertEqual(found[0][0], FLOW)
        self.assertRegex(found[0][1], r"^the steps that run as an agent need 122881 bytes, at most 122880: mine \d+, other \d+$")


if __name__ == "__main__":
    unittest.main()
