"""Reading a checkout: links, paths that leave a folder, limits (contracts/flow-files.md)."""

import os
import unittest

from micold_flow.files import Checkout, Refused, leaves_folder

from .support import project


class Reading(unittest.TestCase):
    def setUp(self):
        self.root = project(self, {"a/b.md": "text\n", "a/run.sh": "#!/bin/sh\n", "a/sub/c": b"\xff\x00"})
        os.chmod(self.root / "a/run.sh", 0o755)
        self.checkout = Checkout(self.root)

    def refused(self, call, *arguments):
        with self.assertRaises(Refused) as caught:
            call(*arguments)
        return caught.exception.path, caught.exception.reason

    def test_a_file_and_what_is_not_there(self):
        self.assertEqual(self.checkout.read("a/b.md"), b"text\n")
        self.assertIsNone(self.checkout.read("a/none"))
        self.assertIsNone(self.checkout.read("a"))

    def test_a_folder_with_all_below_it(self):
        self.assertEqual(self.checkout.folder("a"),
                         {"b.md": (b"text\n", False), "run.sh": (b"#!/bin/sh\n", True), "sub/c": (b"\xff\x00", False)})
        self.assertIsNone(self.checkout.folder("none"))

    def test_a_link_is_refused_wherever_it_stands(self):
        os.symlink("b.md", self.root / "a/link")
        os.symlink("a", self.root / "other")
        reason = "a link reaches outside the step's folder"
        self.assertEqual(self.refused(self.checkout.read, "a/link"), ("a/link", reason))
        self.assertEqual(self.refused(self.checkout.read, "other/b.md"), ("other", reason))
        self.assertEqual(self.refused(self.checkout.folder, "a"), ("a/link", reason))

    def test_a_file_at_the_limit_and_one_byte_above_it(self):
        (self.root / "big").write_bytes(b"x" * 262144)
        self.assertEqual(len(self.checkout.read("big")), 262144)
        (self.root / "big").write_bytes(b"x" * 262145)
        self.assertEqual(self.refused(self.checkout.read, "big"), ("big", "is larger than 256 KiB"))

    def test_a_pipe_is_no_file(self):
        os.mkfifo(self.root / "a/pipe")
        self.assertIsNone(self.checkout.read("a/pipe"))
        self.assertNotIn("pipe", self.checkout.folder("a"))


class Paths(unittest.TestCase):
    def test_what_leaves_the_folder(self):
        for path in ["../x", "a/../../x", "/x", "a/..", "..\\x", "C:\\x"]:
            self.assertTrue(leaves_folder(path), path)
        for path in ["x", "a/x.md", "a/..x", "./x"]:
            self.assertFalse(leaves_folder(path), path)


if __name__ == "__main__":
    unittest.main()
