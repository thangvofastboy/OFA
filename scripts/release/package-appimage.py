#!/usr/bin/env python3
"""Repackage the manual Linux archive as OFA-VERSION-TARGET.AppImage.

Like the .deb, .rpm, and Arch packages, the AppImage ships exactly the files of
Herdr-VERSION-TARGET.tar.gz. It does not bundle shared libraries: it needs the
same system libraries as the other packages (glibc 2.39 or newer, ALSA,
FreeType, Fontconfig, xcb, xkbcommon, the Vulkan loader), so it runs where the
.deb would, without installing anything. appimagetool and its runtime are
pinned by install-appimagetool.sh.
"""
import argparse
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

ARCHES = {"x86_64-unknown-linux-gnu": "x86_64", "aarch64-unknown-linux-gnu": "aarch64"}
DESKTOP = "share/applications/io.github.thangvofastboy.ofa.desktop"
ICON = "share/icons/hicolor/scalable/apps/ofa.svg"
# What the archive must hold; anything else is refused rather than guessed at.
TREE = {
    "bin/ofa", DESKTOP, ICON,
    *(f"share/licenses/ofa/{name}" for name in (
        "LICENSE", "NOTICE", "LICENSE-octicons", "LICENSE-APACHE", "NOTICE.md",
        "SOUND-NOTICE.md", "THIRD-PARTY-NOTICES.txt")),
}
APP_RUN = """#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
exec "$HERE/usr/bin/ofa" "$@"
"""


def extract(archive, destination):
    """Unpack the manual archive into destination/usr, checking every member."""
    with tarfile.open(archive, "r:gz") as tar:
        members = tar.getmembers()
        if not members:
            raise ValueError("The archive is empty")
        root = PurePosixPath(members[0].name).parts[0]
        wanted = {name: None for name in TREE}
        for member in members:
            path = PurePosixPath(member.name)
            if path.is_absolute() or ".." in path.parts or path.parts[0] != root:
                raise ValueError(f"Unsafe archive member: {member.name}")
            relative = "/".join(path.parts[1:])
            if member.isdir() or not relative:
                continue
            if not member.isreg() or relative not in TREE:
                raise ValueError(f"Unexpected archive member: {member.name}")
            wanted[relative] = member
        missing = sorted(name for name, member in wanted.items() if member is None)
        if missing:
            raise ValueError(f"The archive lacks: {', '.join(missing)}")
        for relative, member in wanted.items():
            target = destination / "usr" / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            with tar.extractfile(member) as source, open(target, "wb") as out:
                shutil.copyfileobj(source, out)
            target.chmod(0o755 if relative == "bin/ofa" else 0o644)


def app_dir(archive, destination):
    """Lay out the AppDir appimagetool turns into an image."""
    extract(archive, destination)
    shutil.copyfile(destination / "usr" / ICON, destination / "ofa.svg")
    os.symlink("ofa.svg", destination / ".DirIcon")
    desktop = (destination / "usr" / DESKTOP).read_text()
    if "Exec=ofa\n" not in desktop or "Icon=ofa\n" not in desktop:
        raise ValueError("The desktop entry must launch `ofa` with the `ofa` icon")
    # appimagetool wants the entry at the AppDir root, named like the app.
    (destination / "ofa.desktop").write_text(desktop)
    run = destination / "AppRun"
    run.write_text(APP_RUN)
    run.chmod(0o755)


def package(version, target, archive, output_dir, tool_dir):
    if not re.fullmatch(r"[1-9][0-9]{7}\.[1-9][0-9]*", version):
        raise ValueError("Version must be YYYYMMDD.COUNTER (no v prefix, counter from 1, no leading zeros)")
    if target not in ARCHES:
        raise ValueError("Unsupported Linux target")
    arch = ARCHES[target]
    expected = f"Herdr-{version}-{target}.tar.gz"
    if archive.name != expected or not archive.is_file():
        raise ValueError(f"Expected the manual archive {expected}")
    # appimagetool runs from its extracted copy, so a relative runtime path misses.
    tool_dir = tool_dir.resolve()
    tool, runtime = tool_dir / "appimagetool", tool_dir / f"runtime-{arch}"
    if not tool.is_file() or not runtime.is_file():
        raise ValueError("appimagetool and its runtime are missing; run install-appimagetool.sh")
    if not output_dir.is_dir():
        raise ValueError("Existing output directory required")
    output = output_dir.resolve() / f"OFA-{version}-{target}.AppImage"
    if output.exists() or output.is_symlink():
        raise ValueError(f"Output already exists: {output}")
    with tempfile.TemporaryDirectory(prefix=".herdr-appimage.", dir=output.parent) as scratch:
        root = Path(scratch) / "AppDir"
        root.mkdir()
        app_dir(archive, root)
        partial = Path(scratch) / "out.AppImage"
        # appimagetool sets mksquashfs's timestamps itself and mksquashfs
        # refuses SOURCE_DATE_EPOCH on top of that.
        env = {key: value for key, value in os.environ.items() if key != "SOURCE_DATE_EPOCH"}
        env["ARCH"] = arch
        subprocess.run(
            [str(tool), "--appimage-extract-and-run", "--no-appstream",
             "--runtime-file", str(runtime), str(root), str(partial)],
            check=True, env=env, stdout=subprocess.DEVNULL,
        )
        if not partial.is_file() or partial.stat().st_size == 0:
            raise ValueError("appimagetool wrote no image")
        partial.chmod(0o755)
        if output.exists() or output.is_symlink():
            raise ValueError(f"Output already exists: {output}")
        partial.replace(output)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("version")
    parser.add_argument("target")
    parser.add_argument("archive", type=Path, help="Herdr-VERSION-TARGET.tar.gz from package-linux.sh")
    parser.add_argument("output_dir", type=Path)
    parser.add_argument("--tools", type=Path, required=True, help="directory install-appimagetool.sh filled")
    args = parser.parse_args()
    try:
        print(package(args.version, args.target, args.archive, args.output_dir, args.tools))
    except (OSError, ValueError, subprocess.CalledProcessError, tarfile.TarError) as error:
        sys.exit(str(error))


if __name__ == "__main__":
    main()
