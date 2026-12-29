"""Tests of `words.py`."""

import subprocess
import sys
import tempfile
import unittest


class WordsTest(unittest.TestCase):
    """Tests the output."""

    def test_count(self):
        """Tests the count of the words."""
        with tempfile.NamedTemporaryFile("w") as file:
            file.write("one two\nthree\n")
            file.flush()
            out = subprocess.check_output([sys.executable, "words.py", file.name], text=True)
        self.assertEqual(out, "3\n")
