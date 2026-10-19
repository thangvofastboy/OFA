#!/usr/bin/env python3
"""Generate the icon SVGs from the shared OFA artwork (standard library only)."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ofa_icon_art as art  # noqa: E402

ASSETS = Path(__file__).resolve().parents[1] / "assets/icons"
FILES = (
    ("herdr-linux.svg", "linux", "stable"),
    ("herdr-linux-worktree.svg", "linux", "worktree"),
    ("herdr-ui-icon-clean.svg", "tile", "stable"),
    ("herdr-icon-square-clean.svg", "square", "stable"),
    ("herdr-ui-icon-badge.svg", "badge", "stable"),
)


def main():
    for name, kind, variant in FILES:
        (ASSETS / name).write_text(art.svg(kind, variant))
        print(f"Generated assets/icons/{name}")


if __name__ == "__main__":
    main()
