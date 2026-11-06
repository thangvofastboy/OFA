"""The phone app's version file is raised by one patch and one code."""
import importlib.util
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location("bump", ROOT / "scripts/release/bump-android-version.py")
bump = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(bump)


class BumpTests(unittest.TestCase):
    def test_raises_the_patch_and_the_code_and_keeps_comments(self):
        text = "# note\nversionName=0.3.0\nversionCode=4\n"
        out, name, code = bump.bump(text)
        self.assertEqual((name, code), ("0.3.1", 5))
        self.assertEqual(out, "# note\nversionName=0.3.1\nversionCode=5\n")

    def test_a_file_without_both_versions_is_refused(self):
        with self.assertRaises(ValueError):
            bump.bump("versionName=0.3\nversionCode=4\n")

    def test_the_shipped_file_parses(self):
        _, name, code = bump.bump((ROOT / "android/version.properties").read_text())
        self.assertRegex(name, r"^\d+\.\d+\.\d+$")
        self.assertGreater(code, 0)


if __name__ == "__main__":
    unittest.main()
