"""The shipped icon SVGs come from the shared artwork and can be regenerated."""
from pathlib import Path
import runpy
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[3]
ASSETS = ROOT / "assets/icons"
GENERATOR = runpy.run_path(str(ROOT / "scripts/generate-linux-icons.py"))
SVG = "{http://www.w3.org/2000/svg}"
ART = runpy.run_path(str(ROOT / "scripts/ofa_icon_art.py"))


class IconTests(unittest.TestCase):
    def test_committed_icons_are_reproducible(self):
        for name, kind, variant in GENERATOR["FILES"]:
            with self.subTest(icon=name):
                self.assertEqual((ASSETS / name).read_text(), ART["svg"](kind, variant))

    def test_linux_icons_are_self_contained_discs(self):
        for name in ("herdr-linux.svg", "herdr-linux-worktree.svg"):
            with self.subTest(icon=name):
                root = ET.parse(ASSETS / name).getroot()
                # No full-canvas background, clip, embedded raster, or external
                # reference: the shell gets a transparent, self-contained disc.
                self.assertEqual([child.tag.removeprefix(SVG) for child in root],
                                 ["title", "desc", "circle", "path", "path"])
                self.assertNotIn("href", ET.tostring(root, encoding="unicode"))

    def test_the_macos_tile_matches_the_script_that_renders_it(self):
        root = ET.parse(ASSETS / "herdr-ui-icon-clean.svg").getroot()
        rect = root.find(f"{SVG}rect")
        self.assertEqual([rect.get(k) for k in ("x", "y", "width", "height", "rx")],
                         ["64", "64", "896", "896", "192"])

    def test_an_unknown_variant_is_refused(self):
        with self.assertRaises(KeyError):
            ART["svg"]("linux", "missing")
