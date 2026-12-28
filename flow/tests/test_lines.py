"""The line of a value in a TOML file (specs/3060-project-flows/research.md, R1)."""

import unittest

from micold_flow.lines import Lines, syntax_error

TEXT = '''# framework = 7
framework = 1
note = """
[actions.review]
skip = "not a key"
"""
literal = \'\'\'
x = 1\'\'\'

[ actions . "check" ] # a comment with ] and = in it
replace = { run = "a = b # c", paths = [
  "x]",
] }
after.run = "x"
\'odd key\' = [1,
  2]
[actions.review]
skip = "it's"
'''


class Index(unittest.TestCase):
    def setUp(self):
        self.lines = Lines(TEXT)

    def test_a_value(self):
        self.assertEqual(self.lines.of("framework"), 2)
        self.assertEqual(self.lines.of("literal"), 7)
        self.assertEqual(self.lines.of("actions", "review", "skip"), 18)
        self.assertEqual(self.lines.of("actions", "check", "odd key"), 15)

    def test_a_table(self):
        self.assertEqual(self.lines.of("actions", "check"), 10)

    def test_a_table_that_stands_only_in_a_longer_name(self):
        self.assertEqual(self.lines.of("actions"), 10)

    def test_an_inline_key_has_the_line_of_its_statement(self):
        self.assertEqual(self.lines.of("actions", "check", "replace", "paths"), 11)

    def test_a_dotted_key(self):
        self.assertEqual(self.lines.of("actions", "check", "after"), 14)
        self.assertEqual(self.lines.of("actions", "check", "after", "run"), 14)

    def test_what_is_not_there_has_the_line_of_what_would_hold_it(self):
        self.assertEqual(self.lines.of("actions", "review", "replace"), 17)
        self.assertEqual(self.lines.of("preset"), 1)

    def test_windows_line_ends(self):
        self.assertEqual(Lines("a = 1\r\nb = 2\r\n").of("b"), 2)


class SyntaxErrors(unittest.TestCase):
    def test_the_line_leaves_the_message(self):
        self.assertEqual(syntax_error("a = 1\nb = \n"), (2, "Invalid value"))

    def test_at_the_end_of_the_file(self):
        line, message = syntax_error('a = 1\nb = "x')
        self.assertEqual(line, 2)
        self.assertNotIn("(at", message)

    def test_none(self):
        self.assertIsNone(syntax_error("a = 1\n"))


if __name__ == "__main__":
    unittest.main()
