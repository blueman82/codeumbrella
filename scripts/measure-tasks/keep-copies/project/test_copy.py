import os
import subprocess
import tempfile
import unittest


class CopyTest(unittest.TestCase):
    def test_one_file(self):
        script = os.path.abspath("copy.sh")
        with tempfile.TemporaryDirectory() as folder:
            os.mkdir(os.path.join(folder, "to"))
            with open(os.path.join(folder, "a.txt"), "w") as file:
                file.write("text")
            subprocess.check_call(["sh", script, "to", "a.txt"], cwd=folder)
            with open(os.path.join(folder, "to", "a.txt")) as file:
                self.assertEqual(file.read(), "text")
