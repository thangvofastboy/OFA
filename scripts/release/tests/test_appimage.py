"""The AppImage repackages the manual archive; appimagetool is replaced by a stub."""
import importlib.util
from pathlib import Path
import io
import os
import stat
import tarfile
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location("package_appimage", ROOT / "scripts/release/package-appimage.py")
appimage = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(appimage)

VERSION, TARGET = "20261018.1", "x86_64-unknown-linux-gnu"
DESKTOP = (ROOT / "scripts/release/io.github.thangvofastboy.ofa.desktop").read_text()
# Records what appimagetool was given, then writes an image.
STUB = """#!/usr/bin/env python3
import json, os, shutil, sys
from pathlib import Path
args = sys.argv[1:]
appdir, out = Path(args[-2]), Path(args[-1])
files = sorted(str(p.relative_to(appdir)) for p in appdir.rglob("*") if not p.is_dir())
Path(os.environ["STUB_LOG"]).write_text(json.dumps({"args": args, "arch": os.environ.get("ARCH"),
    "epoch": os.environ.get("SOURCE_DATE_EPOCH"), "files": files,
    "run": (appdir / "AppRun").read_text(), "desktop": (appdir / "ofa.desktop").read_text(),
    "icon": os.readlink(appdir / ".DirIcon")}))
out.write_bytes(b"image")
"""


def archive(path, members=None, root=f"Herdr-{VERSION}-{TARGET}"):
    contents = {name: b"x" for name in appimage.TREE}
    contents[appimage.DESKTOP] = DESKTOP.encode()
    contents.update(members or {})
    with tarfile.open(path, "w:gz") as tar:
        for name, data in contents.items():
            info = tarfile.TarInfo(f"{root}/{name}")
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))


class AppImageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.dir = Path(self.temp.name)
        self.tools = self.dir / "tools"
        self.tools.mkdir()
        tool = self.tools / "appimagetool"
        tool.write_text(STUB)
        tool.chmod(0o755)
        (self.tools / "runtime-x86_64").write_bytes(b"runtime")
        self.out = self.dir / "out"
        self.out.mkdir()
        self.archive = self.dir / f"Herdr-{VERSION}-{TARGET}.tar.gz"
        self.log = self.dir / "log.json"
        os.environ["STUB_LOG"] = str(self.log)
        self.addCleanup(os.environ.pop, "STUB_LOG", None)

    def find(self, name, arch):
        """A stand-in for the build machine's libraries: one file per name."""
        self.assertEqual(arch, "x86_64")
        path = self.dir / "system" / name
        path.parent.mkdir(exist_ok=True)
        path.write_bytes(name.encode())
        return path

    def package(self):
        return appimage.package(VERSION, TARGET, self.archive, self.out, self.tools, self.find)

    def test_the_appdir_holds_the_archive_files_and_a_launcher(self):
        import json
        archive(self.archive)
        os.environ["SOURCE_DATE_EPOCH"] = "1"
        self.addCleanup(os.environ.pop, "SOURCE_DATE_EPOCH", None)
        output = self.package()
        self.assertEqual(output.name, f"OFA-{VERSION}-{TARGET}.AppImage")
        self.assertTrue(output.stat().st_mode & stat.S_IXUSR)
        seen = json.loads(self.log.read_text())
        self.assertEqual(seen["arch"], "x86_64")
        self.assertIsNone(seen["epoch"], "SOURCE_DATE_EPOCH conflicts with appimagetool's own timestamps")
        self.assertIn("--runtime-file", seen["args"])
        self.assertEqual(seen["icon"], "ofa.svg")
        for name in ("AppRun", "ofa.desktop", "ofa.svg", "usr/bin/ofa", f"usr/{appimage.ICON}"):
            self.assertIn(name, seen["files"])
        self.assertIn('exec "$HERE/usr/bin/ofa"', seen["run"])
        for name in appimage.BUNDLED:
            self.assertIn(f"usr/lib/fallback/{name}/{name}", seen["files"])
        self.assertIn("x86-64", seen["run"])
        self.assertNotIn("{tag}", seen["run"])
        self.assertIn("Exec=ofa\n", seen["desktop"])
        self.assertIn("Icon=ofa\n", seen["desktop"])

    def test_a_relative_tools_dir_reaches_appimagetool_as_an_absolute_runtime_path(self):
        import json
        archive(self.archive)
        cwd = os.getcwd()
        os.chdir(self.dir)
        self.addCleanup(os.chdir, cwd)
        appimage.package(VERSION, TARGET, self.archive, self.out, Path("tools"), self.find)
        args = json.loads(self.log.read_text())["args"]
        runtime = Path(args[args.index("--runtime-file") + 1])
        self.assertTrue(runtime.is_absolute(), "appimagetool cannot load a relative runtime path")

    def test_the_shipped_desktop_entry_launches_the_installed_binary_and_icon(self):
        self.assertIn("Exec=ofa\n", DESKTOP)
        self.assertIn("Icon=ofa\n", DESKTOP)

    def test_a_second_run_will_not_overwrite_the_image(self):
        archive(self.archive)
        self.package()
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.package()

    def test_unexpected_unsafe_or_missing_members_are_refused(self):
        cases = {
            "extra": ({"bin/evil": b"x"}, "Unexpected"),
            "escape": ({"../../x": b"x"}, "Unsafe|Unexpected"),
        }
        for name, (members, message) in cases.items():
            with self.subTest(name):
                archive(self.archive, members)
                with self.assertRaisesRegex(ValueError, message):
                    self.package()
        with tarfile.open(self.archive, "w:gz") as tar:
            info = tarfile.TarInfo(f"Herdr-{VERSION}-{TARGET}/bin/ofa")
            tar.addfile(info, io.BytesIO(b""))
        with self.assertRaisesRegex(ValueError, "lacks"):
            self.package()

    def test_a_desktop_entry_that_cannot_launch_is_refused(self):
        archive(self.archive, {appimage.DESKTOP: b"[Desktop Entry]\nExec=OFA\nIcon=OFA\n"})
        with self.assertRaisesRegex(ValueError, "desktop entry"):
            self.package()

    def test_inputs_are_checked(self):
        archive(self.archive)
        for version, target in (("2026.1", TARGET), (VERSION, "x86_64-apple-darwin")):
            with self.subTest(version=version, target=target), self.assertRaises(ValueError):
                appimage.package(version, target, self.archive, self.out, self.tools)
        (self.tools / "runtime-x86_64").unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.package()
