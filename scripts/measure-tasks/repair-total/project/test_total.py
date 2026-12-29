"""Tests of `total.py`."""

import subprocess
import sys
import tempfile
import unittest


class TotalTest(unittest.TestCase):
    """Tests the sum."""

    def test_two_lines(self):
        """Tests a file with two lines."""
        with tempfile.NamedTemporaryFile("w") as file:
            file.write("a,1\nb,2\n")
            file.flush()
            out = subprocess.check_output([sys.executable, "total.py", file.name], text=True)
        self.assertEqual(out, "3\n")
