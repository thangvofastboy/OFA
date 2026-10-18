"""The Windows installer is built by NSIS; makensis is replaced by a stub."""
import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location("package_windows_installer", ROOT / "scripts/release/package-windows-installer.py")
installer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(installer)

VERSION, TARGET = "20261018.1", "x86_64-pc-windows-msvc"
STUB = """#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
args = sys.argv[1:]
defines = dict(a[2:].split("=", 1) for a in args if a.startswith("-D"))
stage = Path(defines["STAGE"])
Path(os.environ["STUB_LOG"]).write_text(json.dumps({"defines": defines, "script": args[-1],
    "files": sorted(str(p.relative_to(stage)) for p in stage.rglob("*") if p.is_file())}))
Path(defines["OUTFILE"]).write_bytes(b"setup")
"""


class WindowsInstallerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.dir = Path(self.temp.name)
        self.stub = self.dir / "makensis"
        self.stub.write_text(STUB)
        self.stub.chmod(0o755)
        self.binary = self.dir / "ofa.exe"
        self.binary.write_bytes(b"MZ")
        self.notices = self.dir / "notices.txt"
        self.notices.write_text("notices")
        self.out = self.dir / "out"
        self.out.mkdir()
        self.log = self.dir / "log.json"
        os.environ["STUB_LOG"] = str(self.log)
        self.addCleanup(os.environ.pop, "STUB_LOG", None)

    def package(self, version=VERSION, target=TARGET):
        return installer.package(version, target, self.binary, self.out, self.notices, str(self.stub))

    def test_the_stage_holds_the_exe_icon_and_licenses(self):
        output = self.package()
        self.assertEqual(output.name, f"Herdr-{VERSION}-{TARGET}-setup.exe")
        seen = json.loads(self.log.read_text())
        self.assertEqual(seen["defines"]["VERSION"], VERSION)
        self.assertEqual(seen["defines"]["VERSION4"], "2026.1018.1.0")
        self.assertTrue(seen["script"].endswith("ofa-installer.nsi"))
        for name in ("ofa.exe", "ofa.ico", "licenses/LICENSE", "licenses/THIRD-PARTY-NOTICES.txt"):
            self.assertIn(name, seen["files"])

    def test_the_four_part_version_fits_a_windows_file_version(self):
        self.assertEqual(installer.four_part("20260102.7"), "2026.102.7.0")
        with self.assertRaises(ValueError):
            installer.four_part("20260102.70000")

    def test_a_second_run_will_not_overwrite_and_bad_input_is_refused(self):
        self.package()
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.package()
        for version, target in (("1.2", TARGET), (VERSION, "x86_64-unknown-linux-gnu")):
            with self.subTest(version=version, target=target), self.assertRaises(ValueError):
                self.package(version, target)

    def test_the_icon_ships_and_the_script_installs_per_user(self):
        self.assertTrue(installer.ICON.is_file())
        script = installer.SCRIPT.read_text()
        self.assertIn("RequestExecutionLevel user", script)
        self.assertIn("$LOCALAPPDATA", script)
        self.assertNotIn("HKLM", script)
        self.assertNotIn("$PROGRAMFILES", script)
