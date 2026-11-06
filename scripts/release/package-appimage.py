#!/usr/bin/env python3
"""Repackage the manual Linux archive as OFA-VERSION-TARGET.AppImage.

Like the .deb, .rpm, and Arch packages, the AppImage ships exactly the files of
Herdr-VERSION-TARGET.tar.gz, plus the few shared libraries minimal desktops
often lack (BUNDLED: xkbcommon, xcb-xkb, wayland-client, the Vulkan loader),
copied from the build machine and used only where the system has none. The
rest it takes from the system
like the other packages (glibc 2.39 or newer, ALSA, FreeType, Fontconfig, xcb):
those are on every desktop, and a bundled copy of them breaks against the
system's own configuration and plugins. appimagetool and its runtime are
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
# keep-sorted start
BUNDLED = (
    "libvulkan.so.1",
    "libwayland-client.so.0",
    "libxcb-xkb.so.1",
    "libxkbcommon-x11.so.0",
    "libxkbcommon.so.0",
)
# keep-sorted end
# ldconfig's tag for each AppImage architecture's libraries.
LDCONFIG_ARCH = {"x86_64": "x86-64", "aarch64": "AArch64"}
# Each bundled library sits in its own directory under usr/lib/fallback, and
# AppRun puts a directory on the path only when the system's cache has no
# library of that name for this architecture. A system copy, which matches its
# own drivers and data, always wins, and where nothing is missing the
# environment, and so every program OFA starts, is left as it was.
APP_RUN = """#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
LDCONFIG=$(command -v ldconfig || echo /sbin/ldconfig)
CACHE=$("$LDCONFIG" -p 2>/dev/null)
EXTRA=
for dir in "$HERE"/usr/lib/fallback/*/; do
    dir=${dir%/}
    name=${dir##*/}
    printf '%s\\n' "$CACHE" | grep -q "[[:space:]]$name (.*{tag}" || EXTRA="${EXTRA:+$EXTRA:}$dir"
done
if [ -n "$EXTRA" ]; then
    export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$EXTRA"
fi
exec "$HERE/usr/bin/ofa" "$@"
"""


def app_run(arch):
    """AppRun for `arch`, matching only that architecture's cache entries."""
    return APP_RUN.replace("{tag}", LDCONFIG_ARCH[arch])


def ldconfig():
    """ldconfig, which is often in /sbin, off a non-root user's PATH."""
    return shutil.which("ldconfig") or "/sbin/ldconfig"


def system_library(name, arch):
    """The build machine's copy of library `name` for `arch`, from ldconfig."""
    listing = subprocess.run([ldconfig(), "-p"], check=True, capture_output=True, text=True).stdout
    tag = LDCONFIG_ARCH[arch]
    for line in listing.splitlines():
        entry, _, path = line.strip().partition(" => ")
        if entry.startswith(f"{name} ") and tag in entry:
            return Path(path)
    raise ValueError(f"The build machine has no {arch} {name} to bundle")


def bundle_libraries(destination, arch, find=system_library):
    """Copy each of BUNDLED into its own usr/lib/fallback directory,
    following symlinks to the file."""
    for name in BUNDLED:
        folder = destination / "usr" / "lib" / "fallback" / name
        folder.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(find(name, arch).resolve(), folder / name)
        (folder / name).chmod(0o644)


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


def app_dir(archive, destination, arch, find=system_library):
    """Lay out the AppDir appimagetool turns into an image."""
    extract(archive, destination)
    bundle_libraries(destination, arch, find)
    shutil.copyfile(destination / "usr" / ICON, destination / "ofa.svg")
    os.symlink("ofa.svg", destination / ".DirIcon")
    desktop = (destination / "usr" / DESKTOP).read_text()
    if "Exec=ofa\n" not in desktop or "Icon=ofa\n" not in desktop:
        raise ValueError("The desktop entry must launch `ofa` with the `ofa` icon")
    # appimagetool wants the entry at the AppDir root, named like the app.
    (destination / "ofa.desktop").write_text(desktop)
    run = destination / "AppRun"
    run.write_text(app_run(arch))
    run.chmod(0o755)


def package(version, target, archive, output_dir, tool_dir, find=system_library):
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
        app_dir(archive, root, arch, find)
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
